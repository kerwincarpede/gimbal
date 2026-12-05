//! One AppKit panel and webview per display. AppKit work stays on the main thread.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ptr::NonNull;
use std::sync::{
    Mutex, RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, sel,
};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSEvent, NSEventMask,
    NSMainMenuWindowLevel, NSPanel, NSResponder, NSScreen, NSStatusWindowLevel, NSWindow,
    NSWindowCollectionBehavior, NSWindowLevel, NSWindowStyleMask, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint, NSRect, NSSize,
};
use tauri::{
    AppHandle, Emitter, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use super::edge;
use super::layout::{self, Frame, Geometry, Layout, Reservation};
use super::overview::Overview;
use super::panels::{OpenPanel, PanelId, Panels};
use super::settings::BarSettings;
use super::wing::{Fold, Presentation};
use super::{Display, Snapshot, Workspaces, ai_usage, device, front_app, settings, system};

const STATE_CHANGED: &str = "bar://state-changed";
const WING_FOLD: &str = "bar://wing-fold";
/// Tells a parked bar's page to unmount, so a hidden webview does no work.
const PARKED: &str = "bar://parked";
/// Tells the page whose panel opened on hover that the pointer left its window.
const POINTER_LEFT: &str = "bar://pointer-left";
static WING_PRESENTATION: AtomicU64 = AtomicU64::new(0);
static VISIBLE: AtomicBool = AtomicBool::new(false);
/// Only a user opening a detail or invoking `bar-focus` takes the keyboard.
static KEYABLE: AtomicBool = AtomicBool::new(false);
/// Lets a panel tell its page it lost the keyboard, which no DOM event reports
/// when another app takes it from a panel in a background app.
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
static RESERVATIONS: RwLock<BTreeMap<String, Reservation>> = RwLock::new(BTreeMap::new());

#[derive(Default)]
struct State {
    request: AtomicU64,
    registry: Mutex<Registry>,
}

#[derive(Default)]
struct Registry {
    revision: u64,
    workspaces: Workspaces,
    /// The app in front, from NSWorkspace activation notifications.
    front_app: Option<front_app::FrontApp>,
    panels: BTreeMap<String, PanelState>,
    details: Panels,
}

#[derive(Clone, PartialEq)]
struct PanelState {
    display: Display,
    shown: bool,
    reservation: Reservation,
    wing: Option<Presentation>,
}

impl PanelState {
    fn interactive(&self) -> bool {
        self.shown && self.wing.is_none_or(|wing| wing.appeared)
    }

    fn catch_up_device(&self, previous: Option<&Self>, reused: bool, send: impl FnOnce()) {
        if !self.shown {
            return;
        }
        // A returning webview may have missed a change to the cup, even if
        // all its device widgets are off. New webviews read on mount.
        if reused
            || previous.is_some_and(|panel| {
                !panel.shown
                    || device::Interests::from_display(&self.display)
                        .newly_visible(device::Interests::from_display(&panel.display))
            })
        {
            send();
        }
    }

    fn notify_after_reconcile(
        &self,
        previous: Option<&Self>,
        reused: bool,
        geometry_changed: bool,
        detail_closed: bool,
        send_snapshot: impl FnOnce(),
        send_reading: impl FnOnce(),
    ) {
        let changed = previous != Some(self);
        let existing = previous.is_some();
        if detail_closed || self.shown && (reused || existing && (changed || geometry_changed)) {
            send_snapshot();
        }
        let before = previous
            .filter(|panel| panel.shown)
            .map(|panel| &panel.display);
        if self.shown
            && (reused || existing && changed)
            && (system::needs_catch_up(before, &self.display)
                || ai_usage::needs_catch_up(before, &self.display))
        {
            send_reading();
        }
    }
}

impl Registry {
    fn snapshot(&self, label: &str, display: &Display) -> Snapshot {
        Snapshot {
            revision: self.revision,
            display: display.clone(),
            workspaces: super::DisplayWorkspaces {
                managing: self.workspaces.managing,
                rows: super::rows_for_display(&self.workspaces.rows, &display.id, display.primary),
            },
            front_app: self.front_app.clone(),
            panel: self.details.get(label).cloned(),
            wing: self.panels.get(label).and_then(|panel| panel.wing),
        }
    }

    fn shows_detail(&self, label: &str, id: PanelId) -> bool {
        self.details.get(label).is_some_and(|panel| panel.id == id)
    }

    fn shows_system_detail(&self, label: &str) -> bool {
        self.details
            .get(label)
            .is_some_and(|panel| panel.id.is_system())
    }

    fn has_visible_ai_widget(&self) -> bool {
        self.panels
            .values()
            .any(|panel| panel.shown && ai_usage::shows_widget(&panel.display))
    }

    /// The visible bars that show the AI usage ring or have its panel open,
    /// and whether they need the providers.
    fn ai_usage_targets(&self, changes: ai_usage::Changes) -> Vec<(String, bool)> {
        self.panels
            .iter()
            .filter(|(_, panel)| panel.shown)
            .filter_map(|(label, panel)| {
                let detail_open = self.shows_detail(label, PanelId::AiUsage);
                let ring = changes.summary && ai_usage::shows_widget(&panel.display);
                let panel_changed = detail_open && (changes.detail || changes.summary);
                (ring || panel_changed).then(|| (label.clone(), detail_open))
            })
            .collect()
    }

    fn device_reading_targets(&self, changes: &device::Changes) -> Vec<String> {
        self.panels
            .iter()
            .filter(|(label, panel)| {
                panel.shown
                    && changes.affects(
                        device::Interests::from_display(&panel.display),
                        self.details
                            .get(label)
                            .is_some_and(|panel| panel.id.is_device()),
                    )
            })
            .map(|(label, _)| label.clone())
            .collect()
    }

    fn system_reading_targets(&self, changes: system::Changes) -> Vec<(String, bool)> {
        self.panels
            .iter()
            .filter(|(_, panel)| panel.shown)
            .filter_map(|(label, panel)| {
                let detail_open = self.shows_system_detail(label);
                let detail_changed =
                    detail_open && (changes.detail || changes.cpu || changes.memory);
                (detail_changed || changes.affects(&panel.display))
                    .then(|| (label.clone(), detail_open))
            })
            .collect()
    }
}

#[derive(Default)]
struct Desktop {
    enabled: bool,
    settings: BarSettings,
    /// Whether AI usage has providers, so displays that never chose show its widget.
    ai_configured: bool,
    asleep: bool,
    closed: BTreeSet<String>,
    panels: BTreeMap<String, Panel>,
    /// Hidden panels kept for reuse. Tao's windows are never destroyed: tearing
    /// down a window whose class was swapped aborts in its run-loop observer.
    parked: BTreeMap<String, Panel>,
}

struct Panel {
    window: WebviewWindow,
    /// The frame last applied, or `None` once the panel is parked: AppKit may
    /// move a hidden window, for example when its display disconnects.
    frame: Option<NSRect>,
    closed_frame: Option<NSRect>,
    visible_frame: Option<NSRect>,
    wing_limit: Option<Frame>,
    wing_width: Option<f64>,
    appearance: Option<u64>,
    fold: Fold,
    shown: bool,
    /// Transparent room under the capsule row, where clicks pass through.
    shadow_room: f64,
    /// The window's class before it became a bar panel, so a window that is
    /// no longer needed can be turned back and destroyed safely.
    original_class: Option<&'static objc2::runtime::AnyClass>,
}

thread_local! {
    static DESKTOP: RefCell<Desktop> = RefCell::default();
    static OBSERVER: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
    /// Each bar panel's label by window address. AppKit callbacks look here
    /// rather than in `DESKTOP`, which moves a panel out while hiding it, or in
    /// Tauri, whose window state may be borrowed while AppKit calls back.
    static LABELS: RefCell<Labels> = RefCell::default();
    /// The global mouse monitor that ends keyboard mode on a click in another app.
    static MONITOR: RefCell<Monitoring<Held>> = RefCell::default();
    /// Each shown bar's label and its display's full frame, for `edge::aside`.
    static DISPLAYS: RefCell<Vec<(String, Frame)>> = const { RefCell::new(Vec::new()) };
    /// The bar under the macOS menu bar while the pointer reveals it.
    static ASIDE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Whether macOS hides the menu bar, so the bars sit above its window.
    static MENU_BAR_HIDES: Cell<bool> = const { Cell::new(false) };
    /// The pointer monitors that move a bar under a revealed menu bar.
    static POINTER: RefCell<Option<Pointer>> = const { RefCell::new(None) };
    /// Each panel's last measured height, so it opens at that size instead
    /// of opening tall and resizing once its page has drawn.
    static FITTED: RefCell<BTreeMap<PanelId, f64>> = const { RefCell::new(BTreeMap::new()) };
    /// The bar whose panel opened on hover, and whether the pointer was last
    /// inside its window. Its page closes the panel when the pointer leaves.
    static HOVER: RefCell<Option<(String, bool)>> = const { RefCell::new(None) };
    /// Whether the bars need the pointer watched without a hover panel.
    static POINTER_WANTED: Cell<bool> = const { Cell::new(false) };
}

/// Above the macOS menu bar's window, which macOS 27 keeps over the top of the
/// display even while the menu bar is hidden, where it takes the bar's clicks.
const ABOVE_MENU_BAR: NSWindowLevel = NSStatusWindowLevel + 1;
/// Under the macOS menu bar, so it shows when visible or revealed.
const UNDER_MENU_BAR: NSWindowLevel = NSMainMenuWindowLevel - 1;

/// Global monitors see pointer moves bound for other apps and local ones those
/// bound for Nimble, such as while a bar has the keyboard.
struct Pointer {
    global: Option<Retained<AnyObject>>,
    local: Option<Retained<AnyObject>>,
}

/// The one monitor that may exist, and the bar that has the keyboard. Kept
/// apart from AppKit so its bookkeeping can be tested.
struct Monitoring<T> {
    active: Option<(String, T)>,
}

impl<T> Default for Monitoring<T> {
    fn default() -> Self {
        Self { active: None }
    }
}

impl<T> Monitoring<T> {
    /// Records a new monitor for `label`, returning the one it replaces.
    fn start(&mut self, label: String, token: T) -> Option<T> {
        self.active.replace((label, token)).map(|(_, old)| old)
    }

    /// Takes the monitor and its bar, leaving none.
    fn stop(&mut self) -> Option<(String, T)> {
        self.active.take()
    }

    /// Takes the monitor only when `label` is the bar that has the keyboard,
    /// so hiding one bar never ends another's.
    fn stop_for(&mut self, label: &str) -> Option<(String, T)> {
        if self
            .active
            .as_ref()
            .is_some_and(|(owner, _)| owner == label)
        {
            self.active.take()
        } else {
            None
        }
    }
}

/// What watches for the user leaving the bar: a global mouse monitor and an
/// observer of another app coming to the front, such as with Cmd-Tab.
struct Held {
    mouse: Option<Retained<AnyObject>>,
    activation: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

/// Whether a bar has the keyboard, so the manager can skip the release.
static HOLDING: AtomicBool = AtomicBool::new(false);
/// Distinguishes successive keyboard sessions when a callback is queued.
static MONITOR_SESSION: AtomicU64 = AtomicU64::new(0);

/// Removes the global monitor, if there is one. Skips quietly when called
/// while the monitor is being changed, which only an AppKit callback can cause.
fn stop_monitor() -> Option<String> {
    remove(MONITOR.with(|monitor| monitor.try_borrow_mut().ok()?.stop()))
}

/// Removes the monitor only when `label` is the bar that owns it.
fn stop_monitor_for(label: &str) -> Option<String> {
    remove(MONITOR.with(|monitor| monitor.try_borrow_mut().ok()?.stop_for(label)))
}

fn remove(taken: Option<(String, Held)>) -> Option<String> {
    let (label, held) = taken?;
    HOLDING.store(false, Ordering::Relaxed);
    // SAFETY: The tokens came from `addGlobalMonitorForEventsMatchingMask:handler:`
    // and `addObserverForName:object:queue:usingBlock:` and are removed once,
    // because `stop` handed them over.
    unsafe {
        if let Some(mouse) = held.mouse {
            NSEvent::removeMonitor(&mouse);
        }
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .removeObserver(AsRef::<AnyObject>::as_ref(&*held.activation));
    }
    Some(label)
}

/// Leaves AppKit's callback, then gives the keyboard back from the main thread.
fn defer_click_away(session: u64) {
    if let Some(app) = APP.get().cloned() {
        tauri::async_runtime::spawn(async move {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || click_away(&handle, session));
        });
    }
}

/// Gives the keyboard back before a window or Workspace command runs. Does
/// nothing unless a bar has the keyboard.
pub(crate) fn release_keyboard() {
    let session = MONITOR_SESSION.load(Ordering::Relaxed);
    if HOLDING.load(Ordering::Relaxed)
        && let Some(app) = APP.get()
    {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || click_away(&handle, session));
    }
}

/// Watches for a click in another app while `label` has the keyboard. Global
/// monitors only see events bound for other apps, so any hit means the user
/// clicked away.
fn start_monitor(label: &str) {
    stop_monitor();
    let session = MONITOR_SESSION.fetch_add(1, Ordering::Relaxed) + 1;
    let handler = RcBlock::new(move |_event: NonNull<NSEvent>| defer_click_away(session));
    let activated =
        RcBlock::new(move |_notification: NonNull<NSNotification>| defer_click_away(session));
    // AppKit copies the block, so it lives until the monitor is removed.
    let mask =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let mouse = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &handler);
    // SAFETY: The name is AppKit's constant and the block is only called on the
    // posting thread, where it just queues work.
    let activation = unsafe {
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &activated,
            )
    };
    HOLDING.store(true, Ordering::Relaxed);
    MONITOR.with_borrow_mut(|monitor| monitor.start(label.to_owned(), Held { mouse, activation }));
}

/// The user clicked in another app: give the keyboard back as Escape does.
fn click_away(app: &AppHandle, session: u64) {
    if MONITOR_SESSION.load(Ordering::Relaxed) == session
        && let Some(label) = stop_monitor()
    {
        end_interaction(app, &label);
    }
}

/// Bar labels by native window address. Bar windows are never destroyed while
/// Nimble runs, so an address stays with its label until `forget`.
#[derive(Default)]
struct Labels(BTreeMap<usize, String>);

impl Labels {
    fn remember(&mut self, address: usize, label: &str) {
        self.0.retain(|_, known| known != label);
        self.0.insert(address, label.to_owned());
    }

    fn get(&self, address: usize) -> Option<&str> {
        self.0.get(&address).map(String::as_str)
    }

    fn forget(&mut self, label: &str) {
        self.0.retain(|_, known| known != label);
    }
}

define_class!(
    /// A clickable bar that can leave the current app and its keyboard focus alone.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NimbleWorkspaceBarPanel"]
    struct BarPanel;

    impl BarPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            KEYABLE.load(Ordering::Relaxed)
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key_window(&self) {
            // SAFETY: Calls NSPanel's own implementation with no arguments.
            let _: () = unsafe { objc2::msg_send![super(self), resignKeyWindow] };
            KEYABLE.store(false, Ordering::Relaxed);
            announce_resigned(self);
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain_frame_rect(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
            frame
        }
    }
);

/// Tells the page of the bar whose panel resigned key to leave keyboard mode.
/// Runs inside AppKit, so it touches neither `DESKTOP` nor Tauri's windows.
fn announce_resigned(panel: &BarPanel) {
    let address = std::ptr::from_ref(panel).addr();
    let label = LABELS.with(|labels| Some(labels.try_borrow().ok()?.get(address)?.to_owned()));
    if let Some(label) = label {
        if stop_monitor_for(&label).is_some()
            && let Some(app) = APP.get().cloned()
        {
            // Defer frame changes until AppKit has finished resigning this panel.
            tauri::async_runtime::spawn(async move {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let key_again = handle
                        .get_webview_window(&label)
                        .as_ref()
                        .and_then(native)
                        .is_some_and(NSWindow::isKeyWindow);
                    if !key_again {
                        shrink_detail(&handle, &label);
                        send_resigned(label);
                    }
                });
            });
        } else {
            send_resigned(label);
        }
    }
}

/// Tells a bar's page it no longer has the keyboard, so its outline goes. The
/// event leaves from another thread: Tauri then queues it on the event loop
/// instead of handling it inside an AppKit callback that may run while Tauri
/// is already handling a window.
fn send_resigned(label: String) {
    let Some(app) = APP.get().cloned() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let _ = app.emit_to(label, super::RESIGNED_EVENT, ());
    });
}

define_class!(
    /// Receives screen layout, native Space and sleep notifications.
    #[unsafe(super(NSObject))]
    #[thread_kind = AnyThread]
    #[ivars = AppHandle]
    #[name = "NimbleWorkspaceBarObserver"]
    struct Observer;

    impl Observer {
        #[unsafe(method(barFrontAppChanged:))]
        fn front_app_changed(&self, _notification: &NSNotification) {
            let app = self.ivars().clone();
            let _ = self
                .ivars()
                .run_on_main_thread(move || update_front_app(&app));
        }

        #[unsafe(method(barDisplayChanged:))]
        fn display_changed(&self, notification: &NSNotification) {
            let name = notification.name();
            // SAFETY: The names are AppKit's immutable notification constants.
            let asleep = unsafe {
                if name.isEqualToString(NSWorkspaceScreensDidSleepNotification) {
                    Some(true)
                } else if name.isEqualToString(NSWorkspaceScreensDidWakeNotification) {
                    Some(false)
                } else {
                    None
                }
            };
            let app = self.ivars().clone();
            let _ = self.ivars().run_on_main_thread(move || {
                if let Some(asleep) = asleep {
                    DESKTOP.with_borrow_mut(|desktop| desktop.asleep = asleep);
                }
                if DESKTOP.with_borrow(|desktop| desktop.enabled)
                    && let Some(mtm) = MainThreadMarker::new()
                {
                    reconcile(&app, mtm);
                }
            });
        }
    }
);

pub(super) fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    app.manage(State::default());
    system::start(app);
    ai_usage::start(app);
    device::start(app);
    observe(app);
    let first = app.clone();
    let _ = app.run_on_main_thread(move || update_front_app(&first));
    let handle = app.clone();
    app.listen_any(crate::runtime::CONFIG_CHANGED_EVENT, move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap_or_default();
        if crate::runtime::touches_settings(payload["file"].as_str()) {
            apply(&handle);
        }
    });
    apply(app);
}

fn observe(app: &AppHandle) {
    let observer = Observer::alloc().set_ivars(app.clone());
    // SAFETY: Initialises the allocated NSObject subclass and keeps the
    // observer alive until the main thread exits.
    let observer: Retained<Observer> = unsafe { objc2::msg_send![super(observer), init] };
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let app = NSNotificationCenter::defaultCenter();
    // SAFETY: Both centres call the selector with an NSNotification. The
    // receiver stays alive and the notification names are static.
    unsafe {
        for name in [
            NSWorkspaceActiveSpaceDidChangeNotification,
            NSWorkspaceScreensDidSleepNotification,
            NSWorkspaceScreensDidWakeNotification,
        ] {
            workspace.addObserver_selector_name_object(
                &observer,
                sel!(barDisplayChanged:),
                Some(name),
                None,
            );
        }
        app.addObserver_selector_name_object(
            &observer,
            sel!(barDisplayChanged:),
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
        );
        workspace.addObserver_selector_name_object(
            &observer,
            sel!(barFrontAppChanged:),
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
        );
        // The app kept in the bar while Nimble is in front can quit with no
        // activation to follow.
        workspace.addObserver_selector_name_object(
            &observer,
            sel!(barFrontAppChanged:),
            Some(NSWorkspaceDidTerminateApplicationNotification),
            None,
        );
    }
    OBSERVER.with_borrow_mut(|slot| *slot = Some(observer));
}

/// Reads the app in front and tells every shown bar when it changed. Icons are
/// read once per app, so this stays cheap.
fn update_front_app(app: &AppHandle) {
    let current = front_app::current_front_app();
    let state = app.state::<State>();
    let snapshots = {
        let mut registry = state.registry.lock().unwrap();
        let next = front_app::shown_after(
            &registry.front_app,
            current,
            std::process::id() as i32,
            front_app::is_running,
        );
        if registry.front_app == next {
            return;
        }
        registry.front_app = next;
        registry.revision += 1;
        registry
            .panels
            .iter()
            .filter(|(_, panel)| panel.shown)
            .map(|(label, panel)| (label.clone(), registry.snapshot(label, &panel.display)))
            .collect::<Vec<_>>()
    };
    for (label, snapshot) in snapshots {
        let _ = app.emit_to(label, STATE_CHANGED, snapshot);
    }
}

fn apply(app: &AppHandle) {
    let revision = app.state::<State>().request.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let saved = settings::load(&app);
        let ai_configured = ai_usage::configured(&app);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if handle.state::<State>().request.load(Ordering::Relaxed) != revision {
                return;
            }
            let changed = DESKTOP.with_borrow_mut(|desktop| {
                if desktop.enabled == saved.enabled
                    && desktop.settings == saved
                    && desktop.ai_configured == ai_configured
                {
                    return false;
                }
                if desktop.enabled != saved.enabled {
                    desktop.closed.clear();
                }
                desktop.enabled = saved.enabled;
                desktop.settings = saved;
                desktop.ai_configured = ai_configured;
                true
            });
            if changed && let Some(mtm) = MainThreadMarker::new() {
                reconcile(&handle, mtm);
            }
        });
    });
}

fn label(id: &str) -> String {
    format!("bar-{id}")
}

/// The label of the notch tab that holds a rail's Workspaces.
fn tab_label(id: &str) -> String {
    format!("bar-{id}-tab")
}

/// The window label for a bar or a rail's notch tab.
fn label_for(display: &Display) -> String {
    if display.layout == Layout::NotchTab.name() {
        tab_label(&display.id)
    } else {
        label(&display.id)
    }
}

struct Screen {
    display: Display,
    name: String,
    full: NSRect,
    frame: NSRect,
    visible: NSRect,
    wing_limit: Option<Frame>,
    reservation: Reservation,
    full_screen: bool,
}

fn screens(mtm: MainThreadMarker, saved: &BarSettings, ai_configured: bool) -> Vec<Screen> {
    let screens = NSScreen::screens(mtm);
    let Some(primary) = screens.firstObject() else {
        return Vec::new();
    };
    let desktop_top = primary.frame().size.height;
    let preset = saved.active_preset();
    let mut all: Vec<Screen> = screens
        .iter()
        .enumerate()
        .filter_map(|(index, screen)| {
            let id = crate::workspace::display_uuid(crate::workspace::screen_number(&screen)?)?;
            let full = screen.frame();
            let visible = screen.visibleFrame();
            let notch_height = if objc2::available!(macos = 12.0) {
                screen.safeAreaInsets().top
            } else {
                0.0
            };
            let (notch_width, notch_offset) = if notch_height > 0.0 {
                let left = screen.auxiliaryTopLeftArea().size.width;
                let right = screen.auxiliaryTopRightArea().size.width;
                (
                    (full.size.width - left - right).max(0.0),
                    (left - right) / 2.0,
                )
            } else {
                (0.0, 0.0)
            };
            let choice = saved.displays.get(&id).cloned().unwrap_or_default();
            let id_for_sides = id.clone();
            let layout = Layout::resolve(&choice.layout);
            let Geometry { frame, reservation } = layout::geometry_with_row(
                layout,
                to_frame(full),
                to_frame(visible),
                notch_height,
                desktop_top,
                preset.capsule_row(notch_height > 0.0).ceil(),
            );
            let wing_limit = (layout == Layout::CentreWing)
                .then(|| layout::centre_wing_limit(frame, to_frame(visible), notch_offset));
            let frame = to_rect(frame);
            let full_screen = super::spaces::is_full_screen(&id);
            let display = Display {
                id,
                notch_width,
                notch_height,
                notch_offset,
                layout: layout.name(),
                wing_limit: wing_limit.map(|limit| limit.width),
                narrow: layout::is_narrow(full.size.width),
                widgets: settings::with_ai_default(choice.widgets, ai_configured),
                preset: preset.clone(),
                primary: index == 0,
                window_sides: super::window_sides(&id_for_sides, full.origin.x, full.size.width),
            };
            let name = screen.localizedName().to_string();
            Some(Screen {
                display,
                name,
                full,
                frame,
                visible,
                wing_limit,
                reservation,
                full_screen,
            })
        })
        .collect();
    // A rail keeps its Workspaces at the notch, in a small window of their own,
    // unless that display's Workspaces widget is off.
    let tabs: Vec<Screen> = all
        .iter()
        .filter(|screen| {
            Layout::parse(screen.display.layout).is_some_and(Layout::is_rail)
                && super::shows_workspaces(&screen.display.widgets)
        })
        .map(|screen| {
            let notch_height = screen.display.notch_height;
            let Geometry { frame, reservation } = layout::geometry_with_row(
                Layout::NotchTab,
                to_frame(screen.full),
                to_frame(screen.visible),
                notch_height,
                desktop_top,
                preset.capsule_row(notch_height > 0.0).ceil(),
            );
            Screen {
                display: Display {
                    layout: Layout::NotchTab.name(),
                    wing_limit: None,
                    ..screen.display.clone()
                },
                name: screen.name.clone(),
                full: screen.full,
                frame: to_rect(frame),
                visible: screen.visible,
                wing_limit: None,
                reservation,
                full_screen: screen.full_screen,
            }
        })
        .collect();
    all.extend(tabs);
    all
}

/// Each connected display's id, name and whether it has a camera notch.
pub(super) fn connected(app: &AppHandle) -> Vec<(String, String, bool)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let sent = app.run_on_main_thread(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            let found = screens(mtm, &BarSettings::default(), false)
                .into_iter()
                .filter(|screen| screen.display.layout != Layout::NotchTab.name())
                .map(|screen| {
                    (
                        screen.display.id,
                        screen.name,
                        screen.display.notch_height > 0.0,
                    )
                })
                .collect();
            let _ = sender.send(found);
        }
    });
    if sent.is_err() {
        return Vec::new();
    }
    receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .unwrap_or_default()
}

/// Lays the bars out again with the current settings, from any thread.
pub(super) fn redraw(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            reconcile(&handle, mtm);
        }
    });
}

fn reconcile(app: &AppHandle, mtm: MainThreadMarker) {
    // Move the map out before calling AppKit or Tauri. Both can deliver
    // window events synchronously while a panel is shown or destroyed.
    let (enabled, saved, ai_configured, asleep, closed, mut previous, mut parked) = DESKTOP
        .with_borrow_mut(|desktop| {
            (
                desktop.enabled,
                desktop.settings.clone(),
                desktop.ai_configured,
                desktop.asleep,
                desktop.closed.clone(),
                std::mem::take(&mut desktop.panels),
                std::mem::take(&mut desktop.parked),
            )
        });

    let mut next = BTreeMap::new();
    let mut displays = Vec::new();
    if enabled {
        for Screen {
            display,
            full,
            frame,
            visible,
            wing_limit,
            reservation,
            full_screen,
            ..
        } in screens(mtm, &saved, ai_configured)
        {
            let label = label_for(&display);
            if closed.contains(&label) {
                continue;
            }
            let shown = !asleep && !full_screen;
            let (panel_state, previous_state) = {
                let state = app.state::<State>();
                let mut registry = state.registry.lock().unwrap();
                let prior = registry.panels.get(&label);
                let wing = wing_limit.and_then(|_| {
                    let existing = prior.and_then(|panel| panel.wing);
                    if !shown || prior.is_some_and(|panel| panel.shown) && existing.is_some() {
                        existing
                    } else {
                        Some(Presentation {
                            id: WING_PRESENTATION.fetch_add(1, Ordering::Relaxed) + 1,
                            appeared: false,
                        })
                    }
                });
                let panel_state = PanelState {
                    display,
                    shown,
                    reservation,
                    wing,
                };
                let previous = registry.panels.insert(label.clone(), panel_state.clone());
                (panel_state, previous)
            };
            let changed = previous_state.as_ref() != Some(&panel_state);
            let mut reused = false;
            let panel = previous
                .remove(&label)
                .or_else(|| parked.remove(&label).inspect(|_| reused = true))
                .or_else(|| create_panel(app, &label));
            let Some(mut panel) = panel else {
                remove_panel_state(app, &label);
                continue;
            };
            if wing_limit.is_none() {
                panel.wing_width = None;
                if shown {
                    panel.appearance = None;
                }
            }
            let fitted = wing_limit.map_or(frame, |limit| {
                to_rect(layout::fit_wing(limit, panel.wing_width.unwrap_or(1.0)))
            });
            let geometry_changed = panel.closed_frame != Some(fitted)
                || panel.visible_frame != Some(visible)
                || panel.wing_limit != wing_limit;
            let detail_closed = (changed || geometry_changed) && forget_detail(app, &label);
            if detail_closed && shown {
                stop_monitor_for(&label);
                give_back(app, &label);
            }
            panel.closed_frame = Some(fitted);
            panel.visible_frame = Some(visible);
            panel.wing_limit = wing_limit;
            panel.shadow_room = if panel_state.display.layout == Layout::Capsules.name() {
                layout::SHADOW_BELOW
            } else {
                0.0
            };
            if shown {
                let target = if !changed && !geometry_changed {
                    panel.frame.unwrap_or(fitted)
                } else {
                    fitted
                };
                update_panel(&mut panel, target);
            } else {
                hide(app, &mut panel, !asleep);
            }
            // One entry per display: its notch tab steps aside with its bar.
            if shown && display_label_is_bar(&label) {
                displays.push((label.clone(), to_frame(full)));
            }
            panel_state.notify_after_reconcile(
                previous_state.as_ref(),
                reused,
                geometry_changed,
                detail_closed,
                || emit_snapshot(app, &label),
                || {
                    system::send_current(app, &label);
                    ai_usage::send_current(app, &label);
                },
            );
            panel_state.catch_up_device(previous_state.as_ref(), reused, || {
                device::send_current(app, &label)
            });
            next.insert(label, panel);
        }
    }
    for (label, mut panel) in previous {
        if forget_detail(app, &label) {
            emit_snapshot(app, &label);
        }
        remove_panel_state(app, &label);
        // A disconnected display has nowhere to draw the fold.
        hide(app, &mut panel, !enabled);
        // Tao never destroys the window, so its page stops rendering until
        // the next state it receives brings it back.
        let _ = app.emit_to(&label, PARKED, ());
        // A rail's notch tab exists only while the rail shows it. Once it is
        // not wanted its window is destroyed, so its webview process exits.
        if label.ends_with("-tab") && destroy_panel(&panel) {
            LABELS.with_borrow_mut(|labels| labels.forget(&label));
            continue;
        }
        parked.insert(label, panel);
    }
    DESKTOP.with_borrow_mut(|desktop| {
        desktop.panels = next;
        desktop.parked = parked;
    });
    MENU_BAR_HIDES.set(settings::menu_bar_auto_hide());
    let shadow_rooms = DESKTOP.with_borrow(|desktop| {
        desktop
            .panels
            .values()
            .any(|panel| panel.shadow_room > 0.0 && panel.shown)
    });
    POINTER_WANTED.set((MENU_BAR_HIDES.get() && !displays.is_empty()) || shadow_rooms);
    refresh_pointer_watch();
    DISPLAYS.replace(displays);
    set_levels();
    update_reservations(app);
}

fn to_rect(frame: Frame) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.width, frame.height),
    )
}

fn to_frame(rect: NSRect) -> Frame {
    Frame {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

/// Watches the pointer while the bars need it or a panel opened on hover.
fn refresh_pointer_watch() {
    watch_pointer(POINTER_WANTED.get() || HOVER.with_borrow(Option::is_some));
}

/// Starts or stops the pointer monitors that let a revealed menu bar show.
fn watch_pointer(watch: bool) {
    let watching = POINTER.with_borrow(Option::is_some);
    if watch == watching {
        return;
    }
    if !watch {
        if let Some(pointer) = POINTER.take() {
            for monitor in [pointer.global, pointer.local].into_iter().flatten() {
                // SAFETY: The token came from `addGlobalMonitorForEventsMatchingMask:handler:`
                // or its local counterpart, and is removed only once.
                unsafe { NSEvent::removeMonitor(&monitor) };
            }
        }
        ASIDE.replace(None);
        return;
    }
    let mask = NSEventMask::MouseMoved
        | NSEventMask::LeftMouseDragged
        | NSEventMask::RightMouseDragged
        | NSEventMask::OtherMouseDragged;
    // AppKit copies the blocks and calls them on the main thread.
    let global = RcBlock::new(|_event: NonNull<NSEvent>| pointer_moved());
    let local = RcBlock::new(|event: NonNull<NSEvent>| {
        pointer_moved();
        event.as_ptr()
    });
    let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global);
    // SAFETY: The block returns the event it was given, which is valid.
    let local = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local) };
    POINTER.replace(Some(Pointer { global, local }));
}

/// Moves the bar on the pointer's display under the menu bar while the
/// pointer reveals it, and back above once it leaves.
fn pointer_moved() {
    let location = NSEvent::mouseLocation();
    pass_clicks_through_shadow_room((location.x, location.y));
    watch_hover_panel((location.x, location.y));
    if !MENU_BAR_HIDES.get() {
        return;
    }
    let Some(next) = DISPLAYS.with(|displays| {
        let displays = displays.try_borrow().ok()?;
        let current = ASIDE.with_borrow(Clone::clone);
        let next = edge::aside(
            current.as_deref(),
            (location.x, location.y),
            displays
                .iter()
                .map(|(label, frame)| (label.as_str(), *frame)),
        )
        .map(str::to_owned);
        (next != current).then_some(next)
    }) else {
        return;
    };
    // A bar comes back above only once macOS has hidden its menu bar, so the
    // two never show at once while the menu bar slides away.
    if let Some(current) = ASIDE.with_borrow(Clone::clone)
        && next.as_deref() != Some(current.as_str())
        && menu_bar_still_showing(&current)
    {
        recheck_aside();
        return;
    }
    ASIDE.replace(next);
    set_levels();
}

/// Whether macOS still shows the menu bar on the display of the bar `label`.
fn menu_bar_still_showing(label: &str) -> bool {
    use core_foundation::base::{CFType, TCFType};
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use core_graphics::display::CGDisplay;
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer,
        kCGWindowListOptionOnScreenOnly, kCGWindowOwnerName,
    };
    let Some(display) = DISPLAYS.with(|displays| {
        displays
            .try_borrow()
            .ok()?
            .iter()
            .find(|(owner, _)| owner == label)
            .map(|(_, frame)| *frame)
    }) else {
        return false;
    };
    let Some(list) = copy_window_info(kCGWindowListOptionOnScreenOnly, kCGNullWindowID) else {
        return false;
    };
    // SAFETY: The window-list keys are constant CF strings.
    let (owner_key, layer_key, bounds_key) = unsafe {
        (
            CFString::wrap_under_get_rule(kCGWindowOwnerName),
            CFString::wrap_under_get_rule(kCGWindowLayer),
            CFString::wrap_under_get_rule(kCGWindowBounds),
        )
    };
    let number = |dictionary: &CFDictionary<CFString, CFType>, key: &str| {
        dictionary
            .find(CFString::new(key))
            .and_then(|value| value.downcast::<CFNumber>())
            .and_then(|value| value.to_f64())
    };
    let mut menu_bars = Vec::new();
    for item in list.get_all_values() {
        if item.is_null() {
            continue;
        }
        // SAFETY: Each item of the window list is a live CFDictionary.
        let info: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(item.cast()) };
        // The menu bar is the Window Server's window at the main menu level.
        let owner = info
            .find(&owner_key)
            .and_then(|value| value.downcast::<CFString>())
            .map(|value| value.to_string());
        let layer = info
            .find(&layer_key)
            .and_then(|value| value.downcast::<CFNumber>())
            .and_then(|value| value.to_i64());
        if owner.as_deref() != Some("Window Server") || layer != Some(24) {
            continue;
        }
        let Some(bounds) = info
            .find(&bounds_key)
            .and_then(|value| value.downcast::<CFDictionary>())
        else {
            continue;
        };
        // SAFETY: The bounds dictionary maps CF strings to CF numbers.
        let bounds: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(bounds.as_concrete_TypeRef()) };
        if let (Some(x), Some(y), Some(width), Some(height)) = (
            number(&bounds, "X"),
            number(&bounds, "Y"),
            number(&bounds, "Width"),
            number(&bounds, "Height"),
        ) {
            menu_bars.push(Frame {
                x,
                y,
                width,
                height,
            });
        }
    }
    edge::menu_bar_showing(&menu_bars, display, CGDisplay::main().bounds().size.height)
}

/// Looks at the pointer and the menu bar again shortly, while a bar waits for
/// the menu bar to hide. One check is queued at a time.
fn recheck_aside() {
    static QUEUED: AtomicBool = AtomicBool::new(false);
    if QUEUED.swap(true, Ordering::Relaxed) {
        return;
    }
    let Some(app) = APP.get().cloned() else {
        QUEUED.store(false, Ordering::Relaxed);
        return;
    };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(60));
        let _ = app.run_on_main_thread(|| {
            QUEUED.store(false, Ordering::Relaxed);
            pointer_moved();
        });
    });
}

/// Tells the page of a panel opened on hover once the pointer leaves its
/// window. WebKit can miss that in a window that is not key.
fn watch_hover_panel(pointer: (f64, f64)) {
    let Some((label, was_inside)) = HOVER.with(|hover| hover.try_borrow().ok()?.clone()) else {
        return;
    };
    let frame = DESKTOP.with(|desktop| {
        let desktop = desktop.try_borrow().ok()?;
        Some(native(&desktop.panels.get(&label)?.window)?.frame())
    });
    let Some(frame) = frame else {
        return;
    };
    let inside = layout::contains(to_frame(frame), pointer);
    if inside == was_inside {
        return;
    }
    HOVER.with(|hover| {
        if let Ok(mut hover) = hover.try_borrow_mut()
            && let Some((_, last)) = hover.as_mut()
        {
            *last = inside;
        }
    });
    if !inside && let Some(app) = APP.get() {
        let _ = app.emit_to(label.as_str(), POINTER_LEFT, ());
    }
}

/// Lets clicks in the transparent shadow room under a capsule row reach the
/// windows beneath. The room is only passthrough while the bar is closed at
/// its resting frame; an open panel owns the whole window.
fn pass_clicks_through_shadow_room(pointer: (f64, f64)) {
    DESKTOP.with(|desktop| {
        let Ok(desktop) = desktop.try_borrow() else {
            return;
        };
        for panel in desktop.panels.values() {
            if panel.shadow_room <= 0.0 || !panel.shown || panel.fold.pending() {
                continue;
            }
            let (Some(window), Some(closed)) = (native(&panel.window), panel.closed_frame) else {
                continue;
            };
            let resting = window.frame() == closed;
            let pass =
                resting && layout::in_shadow_room(to_frame(closed), panel.shadow_room, pointer);
            if window.ignoresMouseEvents() != pass {
                window.setIgnoresMouseEvents(pass);
            }
        }
    });
}

/// Puts each bar above the menu bar's window, or under it while macOS shows
/// the menu bar or reveals it on that display.
fn set_levels() {
    let aside = ASIDE.with_borrow(Clone::clone);
    let above = MENU_BAR_HIDES.get();
    DESKTOP.with(|desktop| {
        let Ok(desktop) = desktop.try_borrow() else {
            return;
        };
        for (label, panel) in &desktop.panels {
            let level = if above && !steps_aside(label, aside.as_deref()) {
                ABOVE_MENU_BAR
            } else {
                UNDER_MENU_BAR
            };
            if let Some(window) = native(&panel.window)
                && window.level() != level
            {
                window.setLevel(level);
            }
        }
    });
}

/// Destroys a hidden bar window so its webview process exits. Tao aborts when
/// it tears down a window of a swapped class, so the window is turned back
/// into its own class first. Answers whether it was destroyed; a window that
/// cannot be turned back stays parked instead.
fn destroy_panel(panel: &Panel) -> bool {
    let (Some(window), Some(original)) = (native(&panel.window), panel.original_class) else {
        return false;
    };
    window.orderOut(None);
    window.setIgnoresMouseEvents(false);
    window.setStyleMask(window.styleMask() & !NSWindowStyleMask::NonactivatingPanel);
    let object: &AnyObject = window.as_ref();
    // SAFETY: The window is hidden on the main thread, and `original` is the
    // class it had before `convert` swapped it for the fieldless bar panel.
    unsafe { objc2::ffi::object_setClass(std::ptr::from_ref(object).cast_mut(), original) };
    let _ = panel.window.destroy();
    true
}

fn create_panel(app: &AppHandle, label: &str) -> Option<Panel> {
    let window =
        WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html?window=bar".into()))
            .title("Workspace bar")
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .accept_first_mouse(true)
            .visible(false)
            .build()
            .ok()?;
    let original_class = native(&window).map(|native| {
        let object: &AnyObject = native.as_ref();
        object.class()
    });
    if let Some(native) = native(&window)
        && convert(native)
    {
        let address = std::ptr::from_ref(native).addr();
        LABELS.with_borrow_mut(|labels| labels.remember(address, label));
        return Some(Panel {
            window,
            frame: None,
            closed_frame: None,
            visible_frame: None,
            wing_limit: None,
            wing_width: None,
            appearance: None,
            fold: Fold::default(),
            shown: false,
            shadow_room: 0.0,
            original_class,
        });
    }
    remove_panel_state(app, label);
    // The class was not swapped, so this window is safe to destroy.
    let _ = window.destroy();
    None
}

/// Takes a panel off screen without tearing its window down. The cached frame
/// is dropped so a reused panel always gets its frame applied before showing.
fn hide(app: &AppHandle, panel: &mut Panel, animate: bool) {
    if !panel.shown || animate && panel.fold.pending() {
        return;
    }
    KEYABLE.store(false, Ordering::Relaxed);
    let label = panel.window.label().to_owned();
    stop_monitor_for(&label);
    send_resigned(label.clone());
    let appearance = panel.appearance.take();
    if let Some(window) = native(&panel.window)
        && let Some(id) = appearance.filter(|_| animate)
        && app.emit_to(&label, WING_FOLD, id).is_ok()
    {
        window.setIgnoresMouseEvents(true);
        let timeout = panel.fold.start(id);
        let app = app.clone();
        // One bounded fallback per disappearance, never a timer at rest. A
        // WebKit process that is suspended or gone cannot keep the bar showing.
        std::thread::spawn(move || {
            std::thread::sleep(timeout);
            let _ = app.run_on_main_thread(move || finish_fold(&label, id));
        });
    } else {
        panel.fold.cancel();
        order_out(panel);
    }
}

fn finish_fold(label: &str, id: u64) {
    DESKTOP.with_borrow_mut(|desktop| {
        if let Some(panel) = desktop
            .panels
            .get_mut(label)
            .or_else(|| desktop.parked.get_mut(label))
            && panel.fold.finish(id)
        {
            order_out(panel);
        }
    });
}

fn order_out(panel: &mut Panel) {
    if let Some(window) = native(&panel.window) {
        window.orderOut(None);
        window.setIgnoresMouseEvents(false);
    }
    panel.shown = false;
    panel.frame = None;
}

/// Only the current bar and presentation can resize or hide its panel.
pub(super) fn wing_update(
    app: &AppHandle,
    label: &str,
    id: u64,
    width: Option<f64>,
) -> Result<(), String> {
    if width.is_some_and(|width| !width.is_finite() || width <= 0.0) {
        return Err("The Workspace bar width must be positive.".into());
    }
    let handle = app.clone();
    let label = label.to_owned();
    on_main(app, move |_| match width {
        Some(width) => measure_wing(&handle, &label, id, width),
        None => finish_fold(&label, id),
    })
}

fn measure_wing(app: &AppHandle, label: &str, id: u64, width: f64) {
    let state = app.state::<State>();
    let detail_open = {
        let registry = state.registry.lock().unwrap();
        let current = registry
            .panels
            .get(label)
            .is_some_and(|panel| panel.shown && panel.wing.is_some_and(|wing| wing.id == id));
        if !current {
            return;
        }
        registry.details.get(label).is_some()
    };
    let appeared = DESKTOP.with_borrow_mut(|desktop| {
        let panel = desktop.panels.get_mut(label)?;
        let limit = panel.wing_limit?;
        let frame = to_rect(layout::fit_wing(limit, width));
        panel.wing_width = Some(frame.size.width);
        panel.closed_frame = Some(frame);
        // A panel grows the native window independently of the wing. Any new
        // measured width becomes the closed frame without shrinking the panel.
        if !detail_open {
            update_panel(panel, frame);
        }
        (panel.appearance.replace(id) != Some(id)).then_some(())
    });
    if appeared.is_some() {
        if let Some(wing) = state
            .registry
            .lock()
            .unwrap()
            .panels
            .get_mut(label)
            .and_then(|panel| panel.wing.as_mut())
        {
            wing.appeared = true;
        }
        emit_snapshot(app, label);
    }
}

fn native(window: &WebviewWindow) -> Option<&NSWindow> {
    let ptr = window.ns_window().ok()?;
    // SAFETY: Tauri returns this webview's live NSWindow. Only called on the
    // main thread, with the borrow limited to the Tauri handle.
    unsafe { ptr.cast::<NSWindow>().as_ref() }
}

fn convert(window: &NSWindow) -> bool {
    let object: &AnyObject = window.as_ref();
    if !crate::leader::panel::swappable(object.class(), BarPanel::class(), NSWindow::class()) {
        return false;
    }
    // SAFETY: The subclass adds no instance fields and the caller is on the
    // main thread. As in the leader panel, the existing Tao fields stay put.
    unsafe {
        objc2::ffi::object_setClass(std::ptr::from_ref(object).cast_mut(), BarPanel::class())
    };
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenNone,
    );
    window.setLevel(UNDER_MENU_BAR);
    window.setHidesOnDeactivate(false);
    true
}

fn update_panel(panel: &mut Panel, frame: NSRect) {
    let Some(window) = native(&panel.window) else {
        return;
    };
    if panel.fold.cancel() {
        window.setIgnoresMouseEvents(false);
    }
    if frame_stale(panel.frame, window.frame(), frame) {
        window.setFrame_display(frame, true);
        panel.frame = Some(frame);
        // A new frame takes clicks again until the pointer says otherwise.
        if panel.shadow_room > 0.0 && window.ignoresMouseEvents() {
            window.setIgnoresMouseEvents(false);
        }
    }
    if !panel.shown {
        window.orderFrontRegardless();
        panel.shown = true;
    }
}

/// Whether a panel needs `target` applied: nothing applied since it was
/// created or parked, a different target, or AppKit moved the window.
fn frame_stale(applied: Option<NSRect>, actual: NSRect, target: NSRect) -> bool {
    applied != Some(target) || actual != target
}

/// Runs on the main thread and waits for the answer.
fn on_main<T: Send + 'static>(
    app: &AppHandle,
    work: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
) -> Result<T, String> {
    if let Some(mtm) = MainThreadMarker::new() {
        return Ok(work(mtm));
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            let _ = sender.send(work(mtm));
        }
    })
    .map_err(|error| error.to_string())?;
    receiver
        .recv_timeout(std::time::Duration::from_secs(2))
        .map_err(|_| "The Workspace bar did not answer.".to_owned())
}

/// Makes the bar on the display with the focused window the key window and
/// tells its page to take the keyboard. Nimble stays in the background.
pub(super) fn focus(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let target = on_main(app, move |mtm| {
        let wanted = NSScreen::mainScreen(mtm)
            .and_then(|screen| crate::workspace::screen_number(&screen))
            .and_then(crate::workspace::display_uuid);
        let target = {
            let state = handle.state::<State>();
            let registry = state.registry.lock().unwrap();
            wanted
                .and_then(|id| {
                    keyboard_label(&id, |label| {
                        registry
                            .panels
                            .get(label)
                            .is_some_and(PanelState::interactive)
                    })
                })
                .or_else(|| {
                    registry
                        .panels
                        .iter()
                        .find_map(|(label, panel)| panel.interactive().then(|| label.clone()))
                })?
        };
        take_keyboard(target)
    })?;
    let label = target.ok_or("No Workspace bar is showing.")?;
    app.emit_to(label, super::FOCUS_EVENT, ())
        .map_err(|error| error.to_string())
}

/// Makes `target` the key window and watches for the user leaving it.
fn take_keyboard(target: String) -> Option<String> {
    DESKTOP.with_borrow(|desktop| {
        let window = native(&desktop.panels.get(&target)?.window)?;
        KEYABLE.store(true, Ordering::Relaxed);
        window.makeKeyWindow();
        // The bar keeps key status without accepting incidental focus.
        KEYABLE.store(false, Ordering::Relaxed);
        // Replaces the monitor of any bar that had the keyboard before.
        start_monitor(&target);
        Some(target)
    })
}

/// Moves the keyboard from a rail's notch tab to its rail, or back, when the
/// keyboard steps past the last or first stop of `from`. Answers whether it
/// moved; the page wraps around its own stops when it did not.
pub(super) fn pass_keyboard(app: &AppHandle, from: &str, forward: bool) -> Result<bool, String> {
    let Some(to) = keyboard_sibling(from) else {
        return Ok(false);
    };
    let handle = app.clone();
    let from = from.to_owned();
    let passed = on_main(app, move |_| {
        let holds = MONITOR.with_borrow(|monitor| {
            monitor
                .active
                .as_ref()
                .is_some_and(|(owner, _)| *owner == from)
        });
        let shown = handle
            .state::<State>()
            .registry
            .lock()
            .unwrap()
            .panels
            .get(&to)
            .is_some_and(PanelState::interactive);
        (holds && shown).then(|| take_keyboard(to)).flatten()
    })?;
    let Some(label) = passed else {
        return Ok(false);
    };
    app.emit_to(label, super::FOCUS_EVENT, pass_start(forward))
        .map_err(|error| error.to_string())?;
    Ok(true)
}

/// Where focus lands in the window the keyboard passed to.
fn pass_start(forward: bool) -> &'static str {
    if forward { "first" } else { "last" }
}

/// The other window of a rail display: the rail for its notch tab, and the
/// notch tab for a bar. Only a rail's bar has a notch tab.
fn keyboard_sibling(label: &str) -> Option<String> {
    if let Some(bar) = label.strip_suffix("-tab") {
        return bar.starts_with("bar-").then(|| bar.to_owned());
    }
    label.starts_with("bar-").then(|| format!("{label}-tab"))
}

/// Whether a label is a display's bar rather than a rail's notch tab.
fn display_label_is_bar(label: &str) -> bool {
    !label.ends_with("-tab")
}

/// Whether a bar window steps under the menu bar while `aside`, the bar on
/// the pointer's display, does: that bar and its rail's notch tab.
fn steps_aside(label: &str, aside: Option<&str>) -> bool {
    aside.is_some_and(|aside| label == aside || label.strip_suffix("-tab") == Some(aside))
}

/// The bar that takes the keyboard on a display: a rail's notch tab, which
/// holds its Workspaces, or else the display's bar. Tab moves on from the
/// notch tab to the rail's readings through `pass_keyboard`.
fn keyboard_label(id: &str, interactive: impl Fn(&str) -> bool) -> Option<String> {
    [tab_label(id), label(id)]
        .into_iter()
        .find(|label| interactive(label))
}

/// Takes the keyboard back from the bar so the app in front has it again.
pub(super) fn release(app: &AppHandle, label: &str) {
    let label = label.to_owned();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        stop_monitor_for(&label);
        end_interaction(&handle, &label);
    });
}

/// Drops key from a bar and tells its page, so the app in front has the keyboard.
fn give_back(app: &AppHandle, label: &str) {
    KEYABLE.store(false, Ordering::Relaxed);
    let window = app.get_webview_window(label);
    if let Some(native) = window.as_ref().and_then(native)
        && native.isKeyWindow()
    {
        // Closing and reopening the panel hands key status to the app in front.
        native.orderOut(None);
        native.orderFrontRegardless();
    }
    send_resigned(label.to_owned());
}

pub(super) fn is_detail_open(app: &AppHandle, id: PanelId) -> bool {
    app.try_state::<State>()
        .is_some_and(|state| state.registry.lock().unwrap().details.is_open(id))
}

/// Labels and session IDs for the open detail, so the manager can skip its
/// sampling altogether when there is no consumer.
pub(crate) fn open_sessions(app: &AppHandle, id: PanelId) -> Vec<(String, u64)> {
    let Some(state) = app.try_state::<State>() else {
        return Vec::new();
    };
    state.registry.lock().unwrap().details.sessions(id)
}

pub(super) fn open_detail(
    app: &AppHandle,
    label: &str,
    id: PanelId,
    hover: bool,
) -> Result<(), String> {
    let handle = app.clone();
    let label = label.to_owned();
    on_main(app, move |_| show_detail(&handle, &label, id, hover))?
}

fn show_detail(app: &AppHandle, label: &str, id: PanelId, hover: bool) -> Result<(), String> {
    let state = app.state::<State>();
    let (layout, session, row_count) = {
        let registry = state.registry.lock().unwrap();
        let panel = registry
            .panels
            .get(label)
            .filter(|panel| panel.interactive())
            .ok_or("This window has no visible Workspace bar.")?;
        if id == PanelId::Overview && !registry.workspaces.managing {
            return Err("Window management is off.".into());
        }
        if id == PanelId::AiUsage && !ai_usage::shows_widget(&panel.display) {
            return Err("Turn on the AI usage widget on the Bar page first.".into());
        }
        let rows = registry
            .workspaces
            .rows
            .iter()
            .map(|row| row.display_id.as_deref())
            .collect::<BTreeSet<_>>()
            .len();
        (
            Layout::from_name(panel.display.layout).unwrap_or(Layout::Full),
            registry.revision + 1,
            rows,
        )
    };

    if let Some(previous) = MONITOR
        .with_borrow(|monitor| monitor.active.as_ref().map(|(owner, _)| owner.clone()))
        .filter(|previous| previous != label)
    {
        stop_monitor_for(&previous);
        end_interaction(app, &previous);
    }

    let detail = DESKTOP
        .with_borrow_mut(|desktop| {
            let panel = desktop.panels.get_mut(label)?;
            let closed = panel.closed_frame?;
            let visible = panel.visible_frame?;
            let fitted = FITTED.with_borrow(|fitted| fitted.get(&id).copied());
            let (frame, detail) =
                detail_frame(closed, visible, layout, id, session, row_count, fitted);
            let window = native(&panel.window)?;
            // A panel opened by hovering leaves the keyboard where it is.
            if !hover {
                KEYABLE.store(true, Ordering::Relaxed);
                window.makeKeyWindow();
                KEYABLE.store(false, Ordering::Relaxed);
                if !window.isKeyWindow() {
                    return None;
                }
            }
            update_panel(panel, frame);
            Some(detail)
        })
        .ok_or("The Workspace bar could not take the keyboard.")?;
    // The pointer is over the reading that opened it.
    HOVER.replace(hover.then(|| (label.to_owned(), true)));
    refresh_pointer_watch();

    commit_detail(&state.registry, label, detail, |label| {
        device::send_current(app, label)
    });
    refresh_system_detail(app);
    if id.is_system() {
        system::catch_up_panel(app, label);
    }
    if id == PanelId::AiUsage {
        ai_usage::catch_up_panel(app, label);
    }
    start_monitor(label);
    emit_snapshot(app, label);
    crate::manager::bar_changed();
    Ok(())
}

/// Sizes the open detail's window to the content the page measured, within
/// the display. Nothing happens when no detail is open or the size is the same.
pub(super) fn fit_detail(
    app: &AppHandle,
    label: &str,
    session: u64,
    height: f64,
) -> Result<(), String> {
    if !height.is_finite() {
        return Err("The panel height must be a number.".into());
    }
    let handle = app.clone();
    let label = label.to_owned();
    on_main(app, move |_| {
        fit_open_detail(&handle, &label, session, height)
    })?
}

fn fit_open_detail(app: &AppHandle, label: &str, session: u64, height: f64) -> Result<(), String> {
    let state = app.state::<State>();
    let (layout, open, rows) = {
        let registry = state.registry.lock().unwrap();
        let Some(open) = registry.details.get_session(label, session).cloned() else {
            // No detail is open, or a newer one replaced the sender.
            return Ok(());
        };
        let Some(panel) = registry.panels.get(label) else {
            return Ok(());
        };
        let rows = registry
            .workspaces
            .rows
            .iter()
            .map(|row| row.display_id.as_deref())
            .collect::<BTreeSet<_>>()
            .len();
        (
            Layout::from_name(panel.display.layout).unwrap_or(Layout::Full),
            open,
            rows,
        )
    };
    FITTED.with_borrow_mut(|fitted| fitted.insert(open.id, height));
    let detail = DESKTOP.with_borrow_mut(|desktop| {
        let panel = desktop.panels.get_mut(label)?;
        let closed = panel.closed_frame?;
        let visible = panel.visible_frame?;
        let (frame, detail) = detail_frame(
            closed,
            visible,
            layout,
            open.id,
            open.session,
            rows,
            Some(height),
        );
        if detail == open {
            return None;
        }
        update_panel(panel, frame);
        Some(detail)
    });
    if let Some(detail) = detail {
        commit_detail(&state.registry, label, detail, |_| {});
        emit_snapshot(app, label);
    }
    Ok(())
}

fn commit_detail(
    registry: &Mutex<Registry>,
    label: &str,
    detail: OpenPanel,
    send_device: impl FnOnce(&str),
) {
    let catch_up_device = detail.id.is_device();
    registry.lock().unwrap().details.open(label, detail);
    // Delivery happens after releasing the registry lock.
    if catch_up_device {
        send_device(label);
    }
}

/// The clear space between a bar's edge and its floating panel, in points.
/// Matches `--panel-gap` in `src/bar/panels/panels.css`.
const PANEL_GAP: f64 = 6.0;

/// Room kept inside the native window beyond a panel's outer edges, so the
/// panel's `--lift` shadow (up to 6pt down and 16pt of blur) is not clipped
/// where the window ends on screen. Panel sizes and positions exclude it.
const SHADOW_MARGIN: f64 = 24.0;

/// How far from a display's side edge a panel stays, so it never sits flush
/// against the screen. A wing or notch tab keeps `SHADOW_MARGIN` instead.
const PANEL_EDGE: f64 = 10.0;

/// The height a detail panel's window starts with, before the page reports
/// the content's own. The display clamps it.
const INITIAL_PANEL_HEIGHT: f64 = 640.0;

/// Extends the native bar along its inner edge and supplies the usable
/// extent of the detail to its page. The bar keeps its original reservation.
fn detail_frame(
    closed: NSRect,
    visible: NSRect,
    layout: Layout,
    id: PanelId,
    session: u64,
    rows: usize,
    fit: Option<f64>,
) -> (NSRect, OpenPanel) {
    // Capsule bars keep transparent shadow room under their row; the panel
    // hangs from the row itself.
    let room = if layout == Layout::Capsules {
        layout::SHADOW_BELOW.min(closed.size.height)
    } else {
        0.0
    };
    let closed = NSRect::new(
        NSPoint::new(closed.origin.x, closed.origin.y + room),
        NSSize::new(closed.size.width, closed.size.height - room),
    );
    // Match the overview's web layout: panel title and padding, then space
    // for each display heading, cards (including wrapped badges), row gap
    // and a non-overlay horizontal scrollbar. Beyond two rows, scroll in
    // the panel instead of extending the native window further. The native
    // window also covers the clear gap between the bar and the floating panel.
    const OVERVIEW_CHROME: f64 = 64.0;
    const OVERVIEW_ROW: f64 = 208.0;
    const MAX_DISPLAY_ROWS: usize = 2;
    let origin = closed.origin;
    let top = origin.y + closed.size.height;
    let visible_right = visible.origin.x + visible.size.width;
    let visible_top = visible.origin.y + visible.size.height;
    let (max_width, desired_height): (f64, f64) = match id {
        PanelId::Overview => (
            720.0,
            OVERVIEW_CHROME + rows.clamp(1, MAX_DISPLAY_ROWS) as f64 * OVERVIEW_ROW,
        ),
        // Widths are the studio's. The page reports each panel's own height
        // once it has drawn, so these start tall and shrink to fit.
        PanelId::Cpu => (380.0, INITIAL_PANEL_HEIGHT),
        PanelId::Memory => (380.0, INITIAL_PANEL_HEIGHT),
        PanelId::AiUsage => (400.0, INITIAL_PANEL_HEIGHT),
        PanelId::Battery => (340.0, INITIAL_PANEL_HEIGHT),
        PanelId::Volume => (320.0, INITIAL_PANEL_HEIGHT),
        PanelId::Clock => (312.0, INITIAL_PANEL_HEIGHT),
    };
    let desired_height = match (id, fit) {
        (PanelId::Overview, _) | (_, None) => desired_height,
        (_, Some(height)) => height.max(1.0),
    };
    let mut frame = closed;
    let (width, height, inset, last_start) = if layout.is_rail() {
        let available_width = if layout == Layout::RailLeft {
            visible_right - origin.x - closed.size.width
        } else {
            origin.x - visible.origin.x
        };
        let width = (available_width - PANEL_GAP - SHADOW_MARGIN).clamp(0.0, max_width);
        let inset = (top - visible_top).max(0.0);
        let height = desired_height.min((closed.size.height - inset - SHADOW_MARGIN).max(0.0));
        frame.size.width += width + PANEL_GAP + SHADOW_MARGIN;
        if layout == Layout::RailRight {
            frame.origin.x -= width + PANEL_GAP + SHADOW_MARGIN;
        }
        (
            width,
            height,
            inset,
            closed.size.height - height - SHADOW_MARGIN,
        )
    } else {
        let height =
            desired_height.min((origin.y - visible.origin.y - PANEL_GAP - SHADOW_MARGIN).max(0.0));
        // Capsules and the full bar span the display, so only a Centre wing
        // or a notch tab window can end beside the panel and needs room for
        // its shadow. Both grow around their centre.
        let centred = matches!(layout, Layout::CentreWing | Layout::NotchTab);
        let side = if centred { SHADOW_MARGIN } else { PANEL_EDGE };
        let width = if centred {
            let centre = origin.x + closed.size.width / 2.0;
            let room = 2.0 * (centre - visible.origin.x).min(visible_right - centre);
            let width = max_width.min((room - 2.0 * side).max(0.0));
            // Enlarge both sides equally so the wing stays on the camera.
            frame.size.width = closed.size.width.max(width + 2.0 * side);
            frame.origin.x = centre - frame.size.width / 2.0;
            width
        } else {
            visible.size.width.min(closed.size.width).min(max_width)
        };
        frame.origin.y -= height + PANEL_GAP + SHADOW_MARGIN;
        frame.size.height += height + PANEL_GAP + SHADOW_MARGIN;
        (
            width,
            height,
            (visible.origin.x - frame.origin.x).max(side),
            (visible_right - frame.origin.x).min(frame.size.width - side) - width,
        )
    };
    (
        frame,
        OpenPanel {
            id,
            session,
            width,
            height,
            inset,
            last_start,
            overview: None,
        },
    )
}

fn emit_snapshot(app: &AppHandle, label: &str) {
    let state = app.state::<State>();
    let snapshot = {
        let mut registry = state.registry.lock().unwrap();
        registry.revision += 1;
        registry
            .panels
            .get(label)
            .map(|panel| registry.snapshot(label, &panel.display))
    };
    if let Some(snapshot) = snapshot {
        let _ = app.emit_to(label, STATE_CHANGED, snapshot);
    }
}

fn refresh_system_detail(app: &AppHandle) {
    let open = app
        .state::<State>()
        .registry
        .lock()
        .unwrap()
        .details
        .any_system();
    system::set_detail_open(app, open);
}

fn forget_detail(app: &AppHandle, label: &str) -> bool {
    if HOVER.with_borrow(|hover| hover.as_ref().is_some_and(|(owner, _)| owner == label)) {
        HOVER.replace(None);
        refresh_pointer_watch();
    }
    let closed = app
        .state::<State>()
        .registry
        .lock()
        .unwrap()
        .details
        .close(label);
    if closed {
        refresh_system_detail(app);
    }
    closed
}

fn shrink_detail(app: &AppHandle, label: &str) {
    if forget_detail(app, label) {
        DESKTOP.with_borrow_mut(|desktop| {
            if let Some(panel) = desktop.panels.get_mut(label)
                && panel.shown
                && !panel.fold.pending()
                && let Some(frame) = panel.closed_frame
            {
                update_panel(panel, frame);
            }
        });
        emit_snapshot(app, label);
    }
}

fn end_interaction(app: &AppHandle, label: &str) {
    shrink_detail(app, label);
    give_back(app, label);
}

pub(super) fn close_detail_command(app: &AppHandle, label: &str) -> Result<(), String> {
    let handle = app.clone();
    let label = label.to_owned();
    on_main(app, move |_| {
        if snapshot(&handle, &label).is_none() {
            return Err("This window has no Workspace bar.".into());
        }
        stop_monitor_for(&label);
        end_interaction(&handle, &label);
        Ok(())
    })?
}

pub(super) fn snapshot(app: &AppHandle, label: &str) -> Option<Snapshot> {
    let state = app.state::<State>();
    let registry = state.registry.lock().unwrap();
    let panel = registry.panels.get(label)?;
    Some(registry.snapshot(label, &panel.display))
}

fn remove_panel_state(app: &AppHandle, label: &str) -> bool {
    forget_detail(app, label);
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .panels
        .remove(label)
        .is_some()
}

pub(super) fn on_close(app: &AppHandle, label: &str) {
    if !label.starts_with("bar-") {
        return;
    }
    LABELS.with_borrow_mut(|labels| labels.forget(label));
    if remove_panel_state(app, label) {
        DESKTOP.with_borrow_mut(|desktop| {
            desktop.panels.remove(label);
            desktop.parked.remove(label);
            desktop.closed.insert(label.to_owned());
        });
        update_reservations(app);
    }
}

/// Closes one display's bar until the setting is switched off and on. The
/// window is hidden and kept, never destroyed.
pub(super) fn close(app: &AppHandle, label: &str) {
    if !label.starts_with("bar-") {
        return;
    }
    let panel = DESKTOP.with_borrow_mut(|desktop| {
        desktop.closed.insert(label.to_owned());
        desktop.panels.remove(label)
    });
    if forget_detail(app, label) {
        emit_snapshot(app, label);
    }
    remove_panel_state(app, label);
    if let Some(mut panel) = panel {
        hide(app, &mut panel, true);
        DESKTOP.with_borrow_mut(|desktop| desktop.parked.insert(label.to_owned(), panel));
    }
    update_reservations(app);
}

/// A hidden bar keeps its space so windows stay put through full screen and
/// sleep; only a bar that is closed or disabled, and so absent, releases it.
fn reservations(panels: &BTreeMap<String, PanelState>) -> (BTreeMap<String, Reservation>, bool) {
    // A rail and its notch tab share a display, so their edges combine.
    let mut reserved: BTreeMap<String, Reservation> = BTreeMap::new();
    for panel in panels.values() {
        let entry = reserved.entry(panel.display.id.clone()).or_default();
        *entry = combine(*entry, panel.reservation);
    }
    (reserved, panels.values().any(|panel| panel.shown))
}

/// Two bars' edges on one display: the lower top edge and each side's rail.
fn combine(first: Reservation, second: Reservation) -> Reservation {
    Reservation {
        top: first.top.max(second.top),
        left: first.left.or(second.left),
        right: first.right.or(second.right),
    }
}

fn update_reservations(app: &AppHandle) {
    let state = app.state::<State>();
    let ((reservations, visible), ai_widget_visible) = {
        let registry = state.registry.lock().unwrap();
        (
            reservations(&registry.panels),
            registry.has_visible_ai_widget(),
        )
    };
    ai_usage::set_visible(app, ai_widget_visible);
    {
        let mut current = RESERVATIONS.write().unwrap();
        if *current != reservations {
            *current = reservations;
            // Tiling notices the area change when it next lays out the tree.
            // Wake it now so closing the bar gives the row back immediately.
            crate::manager::window_settled();
        }
    }
    if VISIBLE.swap(visible, Ordering::Relaxed) != visible {
        system::set_visible(app, visible);
        device::set_visible(app, visible);
        crate::manager::bar_changed();
    }
}

/// The edges the visible bar claims in top-left desktop coordinates.
pub(super) fn reservation(id: &str) -> Option<Reservation> {
    RESERVATIONS.read().unwrap().get(id).copied()
}

/// Whether there is a visible panel to receive Workspace updates.
pub(crate) fn has_visible_panels() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

/// Whether this bar has the panel `id` open.
pub(super) fn has_detail(app: &AppHandle, label: &str, id: PanelId) -> bool {
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .shows_detail(label, id)
}

/// The visible bars that show a change to AI usage, and whether they need providers.
pub(super) fn ai_usage_targets(app: &AppHandle, changes: ai_usage::Changes) -> Vec<(String, bool)> {
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .ai_usage_targets(changes)
}

/// The visible bar webviews with a widget or detail that shows these changes.
pub(super) fn device_reading_targets(app: &AppHandle, changes: &device::Changes) -> Vec<String> {
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .device_reading_targets(changes)
}

/// Whether this bar has a System panel open.
pub(super) fn has_system_detail(app: &AppHandle, label: &str) -> bool {
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .shows_system_detail(label)
}

/// The visible bars that show at least one change, and whether they need detail.
pub(super) fn system_reading_targets(
    app: &AppHandle,
    changes: system::Changes,
) -> Vec<(String, bool)> {
    app.state::<State>()
        .registry
        .lock()
        .unwrap()
        .system_reading_targets(changes)
}

/// Sends the latest changed Workspace state to panels that are still visible.
pub(crate) fn publish(app: &AppHandle, workspaces: Workspaces) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !workspaces.managing {
            for (label, _) in open_sessions(&handle, PanelId::Overview) {
                stop_monitor_for(&label);
                end_interaction(&handle, &label);
            }
        }
        let state = handle.state::<State>();
        let snapshots = {
            let mut registry = state.registry.lock().unwrap();
            if registry.workspaces == workspaces {
                return;
            }
            registry.workspaces = workspaces;
            registry.revision += 1;
            registry
                .panels
                .iter()
                .filter(|(_, panel)| panel.shown)
                .map(|(label, panel)| (label.clone(), registry.snapshot(label, &panel.display)))
                .collect::<Vec<_>>()
        };
        for (label, snapshot) in snapshots {
            let _ = handle.emit_to(label, STATE_CHANGED, snapshot);
        }
    });
}

/// Sends layout detail only to the sessions that requested it. A close and
/// reopen while the manager samples invalidates the old session's payload.
pub(crate) fn publish_overview(app: &AppHandle, sessions: Vec<(String, u64)>, overview: Overview) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        for (label, session) in sessions {
            let changed = handle
                .state::<State>()
                .registry
                .lock()
                .unwrap()
                .details
                .update(&label, session, &overview);
            if changed {
                emit_snapshot(&handle, &label);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(id: &str, shown: bool, bottom: i32) -> (String, PanelState) {
        let display = Display {
            id: id.into(),
            notch_width: 0.0,
            notch_height: 0.0,
            notch_offset: 0.0,
            layout: "full",
            wing_limit: None,
            narrow: false,
            widgets: Vec::new(),
            preset: super::super::preset::Preset::default(),
            primary: false,
            window_sides: None,
        };
        (
            label(id),
            PanelState {
                display,
                shown,
                wing: None,
                reservation: Reservation {
                    top: Some(bottom),
                    ..Reservation::default()
                },
            },
        )
    }

    fn top(bottom: i32) -> Reservation {
        Reservation {
            top: Some(bottom),
            ..Reservation::default()
        }
    }

    #[test]
    fn a_centre_wing_only_takes_input_after_appearing_and_before_folding() {
        let (_, mut panel) = panel("local", true, 32);
        assert!(panel.interactive());
        panel.wing = Some(Presentation {
            id: 1,
            appeared: false,
        });
        assert!(!panel.interactive());
        panel.wing.as_mut().unwrap().appeared = true;
        assert!(panel.interactive());
        panel.shown = false;
        assert!(!panel.interactive());
    }

    #[test]
    fn closing_a_bar_releases_its_space_and_hiding_does_not() {
        let mut panels = BTreeMap::from([panel("a", true, 32), panel("b", false, 40)]);
        let (reserved, visible) = reservations(&panels);
        assert_eq!(
            reserved,
            BTreeMap::from([("a".into(), top(32)), ("b".into(), top(40))])
        );
        assert!(visible);
        panels.remove(&label("a"));
        let (reserved, visible) = reservations(&panels);
        assert_eq!(reserved, BTreeMap::from([("b".into(), top(40))]));
        assert!(!visible);
        panels.clear();
        assert_eq!(reservations(&panels), (BTreeMap::new(), false));
    }

    #[test]
    fn a_returning_bar_gets_the_reading_it_missed_while_another_bar_stayed_visible() {
        let (a, shown_a) = panel("a", true, 32);
        let (b, shown_b) = panel("b", true, 40);
        let cpu_changed = system::Changes {
            cpu: true,
            memory: false,
            detail: false,
        };
        let unchanged = system::Changes {
            cpu: false,
            memory: false,
            detail: false,
        };

        // A full-screen display keeps its hidden entry. A disconnected
        // display removes the entry and parks the webview for reuse.
        for reused in [false, true] {
            let mut registry = Registry::default();
            let mut received = BTreeMap::from([(a.clone(), 20), (b.clone(), 20)]);
            registry.panels.insert(b.clone(), shown_b.clone());
            if !reused {
                registry.panels.extend([panel("a", false, 32)]);
            }

            let current_cpu = 35;
            let targets = registry.system_reading_targets(cpu_changed);
            assert_eq!(targets, [(b.clone(), false)]);
            for (target, _) in targets {
                received.insert(target, current_cpu);
            }
            assert_eq!(received[&a], 20);
            assert_eq!(received[&b], current_cpu);

            let previous = registry.panels.insert(a.clone(), shown_a.clone());
            assert!(registry.system_reading_targets(unchanged).is_empty());
            shown_a.notify_after_reconcile(
                previous.as_ref(),
                reused,
                false,
                false,
                || {},
                || {
                    received.insert(a.clone(), current_cpu);
                },
            );
            assert_eq!(received[&a], current_cpu);
        }
    }

    #[test]
    fn device_changes_skip_uninterested_bars_and_catch_up_on_demand() {
        let (a, disabled_bar) = {
            let (label, mut bar) = panel("a", true, 32);
            bar.display.widgets.push(settings::WidgetSetting {
                id: "battery".into(),
                enabled: false,
            });
            (label, bar)
        };
        let (b, enabled_bar) = panel("b", true, 32);
        let (hidden, hidden_bar) = panel("hidden", false, 32);
        let registry = Mutex::new(Registry {
            panels: BTreeMap::from([
                (a.clone(), disabled_bar.clone()),
                (b.clone(), enabled_bar),
                (hidden, hidden_bar),
            ]),
            ..Registry::default()
        });
        let changes = device::Changes::battery_only();
        let mut cache = device::Snapshot::default();
        cache.revision = 2;
        let mut received = BTreeMap::from([(a.clone(), 1), (b.clone(), 1)]);
        let deliver =
            |label: &str, cache: &device::Snapshot, received: &mut BTreeMap<String, u64>| {
                device::deliver_current(
                    label,
                    || cache.clone(),
                    |label, reading| {
                        received.insert(label.to_owned(), reading.revision);
                    },
                );
            };
        for label in registry.lock().unwrap().device_reading_targets(&changes) {
            deliver(&label, &cache, &mut received);
        }
        assert_eq!(received, BTreeMap::from([(a.clone(), 1), (b.clone(), 2)]));

        commit_detail(
            &registry,
            &a,
            OpenPanel {
                id: PanelId::Clock,
                session: 1,
                width: 440.0,
                height: 340.0,
                inset: 0.0,
                last_start: 100.0,
                overview: None,
            },
            |label| deliver(label, &cache, &mut received),
        );
        assert_eq!(received[&a], cache.revision);
        let mut registry = registry.into_inner().unwrap();
        assert_eq!(
            registry.device_reading_targets(&changes),
            vec![a.clone(), b.clone()]
        );
        registry.details.close(&a);
        assert_eq!(registry.device_reading_targets(&changes), vec![b.clone()]);

        cache.revision = 3;
        let mut enabled = disabled_bar.clone();
        enabled.display.widgets[0].enabled = true;
        enabled.catch_up_device(Some(&disabled_bar), false, || {
            deliver(&a, &cache, &mut received)
        });
        assert_eq!(received[&a], cache.revision);
        enabled.catch_up_device(Some(&enabled), false, || {
            panic!("unchanged widget visibility")
        });
        registry.panels.insert(a.clone(), enabled);
        assert_eq!(registry.device_reading_targets(&changes), vec![a, b]);
    }

    #[test]
    fn display_awake_reaches_visible_bars_even_without_device_widgets() {
        let (a, mut shown) = panel("a", true, 32);
        shown.display.widgets = ["clock", "battery", "volume"]
            .map(|id| settings::WidgetSetting {
                id: id.into(),
                enabled: false,
            })
            .to_vec();
        let (b, other) = panel("b", true, 32);
        let mut hidden = shown.clone();
        hidden.shown = false;
        let registry = Registry {
            panels: BTreeMap::from([
                (a.clone(), shown.clone()),
                (b.clone(), other),
                ("hidden".into(), hidden.clone()),
            ]),
            ..Registry::default()
        };
        assert_eq!(
            registry.device_reading_targets(&device::Changes::display_awake()),
            vec![a, b]
        );

        let mut catch_ups = 0;
        shown.catch_up_device(Some(&hidden), false, || catch_ups += 1);
        shown.catch_up_device(None, true, || catch_ups += 1);
        shown.catch_up_device(None, false, || panic!("new bars read on mount"));
        assert_eq!(catch_ups, 2);
    }

    #[test]
    fn memory_only_updates_go_to_bars_that_show_memory() {
        let (wide, wide_bar) = panel("wide", true, 32);
        let (narrow, mut narrow_bar) = panel("narrow", true, 32);
        narrow_bar.display.narrow = true;
        let (disabled, mut disabled_bar) = panel("disabled", true, 32);
        disabled_bar.display.widgets.push(settings::WidgetSetting {
            id: "memory".into(),
            enabled: false,
        });
        let registry = Registry {
            panels: BTreeMap::from([
                (wide.clone(), wide_bar),
                (narrow, narrow_bar),
                (disabled, disabled_bar),
            ]),
            ..Registry::default()
        };

        let targets = registry.system_reading_targets(system::Changes {
            cpu: false,
            memory: true,
            detail: false,
        });
        assert_eq!(targets, [(wide, false)]);
    }

    #[test]
    fn detail_updates_only_go_to_visible_bars_with_system_open() {
        let (open, mut open_bar) = panel("open", true, 32);
        open_bar.display.narrow = true;
        let ordinary = panel("ordinary", true, 32);
        let hidden = panel("hidden", false, 32);
        let (_, detail) = detail_frame(
            rect(0.0, 950.0),
            rect(0.0, 0.0),
            Layout::Full,
            PanelId::Memory,
            1,
            0,
            None,
        );
        let mut registry = Registry {
            panels: BTreeMap::from([(open.clone(), open_bar), ordinary, hidden.clone()]),
            ..Registry::default()
        };
        registry.details.open(&open, detail.clone());
        registry.details.open(&hidden.0, detail);

        let targets = registry.system_reading_targets(system::Changes {
            detail: true,
            ..system::Changes::default()
        });
        assert_eq!(targets, [(open, true)]);
    }

    #[test]
    fn ai_usage_goes_to_bars_that_show_the_ring_and_panels_that_are_open() {
        let (ring, mut ring_bar) = panel("ring", true, 32);
        ring_bar.display.widgets = vec![settings::WidgetSetting {
            id: "ai".into(),
            enabled: true,
        }];
        let (open, open_bar) = panel("open", true, 32);
        let plain = panel("plain", true, 32);
        let (hidden, mut hidden_bar) = panel("hidden", false, 32);
        hidden_bar.display.widgets = ring_bar.display.widgets.clone();
        let (_, detail) = detail_frame(
            rect(0.0, 950.0),
            rect(0.0, 0.0),
            Layout::Full,
            PanelId::AiUsage,
            1,
            0,
            None,
        );
        let mut registry = Registry {
            panels: BTreeMap::from([
                (ring.clone(), ring_bar),
                (open.clone(), open_bar),
                plain,
                (hidden, hidden_bar),
            ]),
            ..Registry::default()
        };
        registry.details.open(&open, detail);
        assert!(registry.has_visible_ai_widget());

        let summary = ai_usage::Changes {
            summary: true,
            detail: false,
        };
        // The ring is off by default, so a bar without it hears nothing about
        // the summary, but one with its panel open does.
        assert_eq!(
            registry.ai_usage_targets(summary),
            [(open.clone(), true), (ring.clone(), false)]
        );
        let detail_only = ai_usage::Changes {
            summary: false,
            detail: true,
        };
        assert_eq!(registry.ai_usage_targets(detail_only), [(open, true)]);
        assert!(
            registry
                .ai_usage_targets(ai_usage::Changes::default())
                .is_empty()
        );
        registry.panels.get_mut(&ring).unwrap().shown = false;
        assert!(!registry.has_visible_ai_widget());
    }

    #[test]
    fn a_visible_bar_catches_up_when_it_widens_to_show_memory() {
        let (target, wide) = panel("a", true, 32);
        let mut narrow = wide.clone();
        narrow.display.narrow = true;
        let mut registry = Registry {
            panels: BTreeMap::from([(target.clone(), narrow)]),
            ..Registry::default()
        };
        let mut received_memory = 20;
        let current_memory = 35;
        let changes = system::Changes {
            memory: true,
            ..system::Changes::default()
        };
        assert!(registry.system_reading_targets(changes).is_empty());
        assert_eq!(received_memory, 20);

        let previous = registry.panels.insert(target, wide.clone());
        wide.notify_after_reconcile(
            previous.as_ref(),
            false,
            false,
            false,
            || {},
            || received_memory = current_memory,
        );
        assert_eq!(received_memory, current_memory);
    }

    #[test]
    fn a_bar_that_already_shows_its_readings_gets_no_catch_up() {
        let (_, shown) = panel("a", true, 32);
        let mut moved = shown.clone();
        moved.display.layout = "rail-right";
        moved.reservation = top(40);
        let mut narrowed = shown.clone();
        narrowed.display.narrow = true;

        let cases = [
            // Unchanged, or changed only in geometry.
            (Some(&shown), &shown, false, false),
            (Some(&shown), &shown, false, true),
            // Layout and reservation change, but CPU and memory stay shown.
            (Some(&shown), &moved, false, false),
            // Already showed both readings; it now shows only CPU.
            (Some(&shown), &narrowed, false, false),
            // A new, unreused webview fetches its reading when it mounts.
            (None, &shown, false, false),
        ];
        for (previous, next, reused, geometry_changed) in cases {
            let mut sent = false;
            next.notify_after_reconcile(
                previous,
                reused,
                geometry_changed,
                false,
                || {},
                || sent = true,
            );
            assert!(!sent);
        }
    }

    fn rect(x: f64, y: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(1512.0, layout::BAR_HEIGHT))
    }

    #[test]
    fn detail_frames_grow_inward_and_keep_clear_of_the_dock() {
        let visible = NSRect::new(NSPoint::new(80.0, 50.0), NSSize::new(1432.0, 900.0));
        let top = rect(0.0, 950.0);
        let (frame, panel) =
            detail_frame(top, visible, Layout::Full, PanelId::Overview, 1, 2, None);
        assert_eq!(frame.origin.y + frame.size.height, 982.0);
        // The window reaches past the panel's bottom by the shadow's reach.
        assert_eq!(
            frame.size.height,
            top.size.height + PANEL_GAP + panel.height + SHADOW_MARGIN
        );
        assert_eq!(frame.size.width, top.size.width);
        assert_eq!(panel.inset, 80.0);
        // A bar that spans the display keeps its panel off the right edge too.
        assert_eq!(panel.last_start, 1512.0 - PANEL_EDGE - panel.width);

        // A capsule bar's window keeps shadow room under its row; the panel
        // hangs from the row and keeps clear of the display's side edges.
        let capsules = NSRect::new(
            NSPoint::new(0.0, 950.0 - layout::SHADOW_BELOW),
            NSSize::new(1512.0, 32.0 + layout::SHADOW_BELOW),
        );
        let flush = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1512.0, 982.0));
        let (frame, panel) = detail_frame(
            capsules,
            flush,
            Layout::Capsules,
            PanelId::AiUsage,
            1,
            0,
            None,
        );
        assert_eq!(frame.origin.y + frame.size.height, 982.0);
        assert_eq!(
            frame.size.height,
            32.0 + PANEL_GAP + panel.height + SHADOW_MARGIN
        );
        assert_eq!(panel.width, 400.0);
        assert_eq!(panel.inset, PANEL_EDGE);
        assert_eq!(panel.last_start, 1512.0 - PANEL_EDGE - panel.width);

        // The page's measured height replaces the starting one, within the display.
        let (_, fitted) = detail_frame(
            capsules,
            flush,
            Layout::Capsules,
            PanelId::Battery,
            1,
            0,
            Some(280.0),
        );
        assert_eq!(fitted.height, 280.0);
        let (_, tall) = detail_frame(
            capsules,
            flush,
            Layout::Capsules,
            PanelId::Battery,
            1,
            0,
            Some(5_000.0),
        );
        assert_eq!(tall.height, 950.0 - PANEL_GAP - SHADOW_MARGIN);
        let (_, overview) = detail_frame(
            capsules,
            flush,
            Layout::Capsules,
            PanelId::Overview,
            1,
            2,
            Some(90.0),
        );
        assert_ne!(overview.height, 90.0);

        let left = NSRect::new(NSPoint::new(80.0, 50.0), NSSize::new(48.0, 932.0));
        let right = NSRect::new(NSPoint::new(1464.0, 50.0), left.size);
        let (frame, panel) = detail_frame(
            left,
            visible,
            Layout::RailLeft,
            PanelId::Overview,
            1,
            2,
            None,
        );
        assert_eq!(frame.origin, left.origin);
        assert_eq!(
            frame.size.width,
            left.size.width + PANEL_GAP + panel.width + SHADOW_MARGIN
        );
        assert_eq!(panel.width, 720.0);
        assert_eq!(panel.inset, 32.0);
        // A panel pinned to the rail's bottom still leaves room for its shadow.
        assert_eq!(
            panel.last_start + panel.height + SHADOW_MARGIN,
            left.size.height
        );
        let (frame, panel) = detail_frame(
            right,
            visible,
            Layout::RailRight,
            PanelId::Overview,
            1,
            2,
            None,
        );
        assert_eq!(frame.origin.x + frame.size.width, 1512.0);
        assert_eq!(
            frame.origin.x,
            right.origin.x - PANEL_GAP - panel.width - SHADOW_MARGIN
        );
        assert_eq!(frame.size.height, right.size.height);
    }

    #[test]
    fn a_notch_tab_panel_grows_around_the_tab_with_room_for_its_shadow() {
        let tab = NSRect::new(NSPoint::new(486.0, 938.0), NSSize::new(540.0, 44.0));
        let visible = NSRect::new(NSPoint::new(0.0, 50.0), NSSize::new(1512.0, 900.0));
        let (frame, panel) = detail_frame(
            tab,
            visible,
            Layout::NotchTab,
            PanelId::Overview,
            1,
            2,
            None,
        );
        // The overview gets its full 720 points, not the tab's 540.
        assert_eq!(panel.width, 720.0);
        assert_eq!(frame.size.width, 720.0 + 2.0 * SHADOW_MARGIN);
        assert_eq!(frame.origin.x + frame.size.width / 2.0, 756.0);
        assert_eq!(panel.inset, SHADOW_MARGIN);
    }

    #[test]
    fn a_centre_wing_panel_grows_around_the_same_centre_and_stops_at_the_dock() {
        let wing = NSRect::new(NSPoint::new(400.0, 950.0), NSSize::new(200.0, 32.0));
        let visible = NSRect::new(NSPoint::new(180.0, 520.0), NSSize::new(820.0, 430.0));
        let (frame, panel) = detail_frame(
            wing,
            visible,
            Layout::CentreWing,
            PanelId::Overview,
            1,
            2,
            None,
        );
        assert_eq!(frame.origin, NSPoint::new(180.0, 520.0));
        assert_eq!(frame.size, NSSize::new(640.0, 462.0));
        assert_eq!(panel.width, 640.0 - 2.0 * SHADOW_MARGIN);
        assert_eq!(panel.height, 430.0 - PANEL_GAP - SHADOW_MARGIN);
        // The panel stays clear of both window sides by the shadow's reach.
        assert_eq!(
            (panel.inset, panel.last_start),
            (SHADOW_MARGIN, SHADOW_MARGIN)
        );
    }

    #[test]
    fn two_display_rows_fit_when_the_screen_has_room_and_scroll_when_it_does_not() {
        let roomy = NSRect::new(NSPoint::new(0.0, 50.0), NSSize::new(1512.0, 900.0));
        let short = NSRect::new(NSPoint::new(0.0, 700.0), NSSize::new(1512.0, 250.0));
        for layout in [
            Layout::Capsules,
            Layout::Full,
            Layout::RailLeft,
            Layout::RailRight,
        ] {
            let closed = |visible: NSRect| {
                if layout.is_rail() {
                    let x = if layout == Layout::RailLeft {
                        0.0
                    } else {
                        1464.0
                    };
                    NSRect::new(
                        NSPoint::new(x, visible.origin.y),
                        NSSize::new(48.0, 982.0 - visible.origin.y),
                    )
                } else if layout == Layout::Capsules {
                    // The window keeps shadow room under the row.
                    NSRect::new(
                        NSPoint::new(0.0, 950.0 - layout::SHADOW_BELOW),
                        NSSize::new(1512.0, layout::BAR_HEIGHT + layout::SHADOW_BELOW),
                    )
                } else {
                    rect(0.0, 950.0)
                }
            };
            let (frame, one) =
                detail_frame(closed(roomy), roomy, layout, PanelId::Overview, 1, 1, None);
            let (expanded, two) =
                detail_frame(closed(roomy), roomy, layout, PanelId::Overview, 1, 2, None);
            let (_, many) =
                detail_frame(closed(roomy), roomy, layout, PanelId::Overview, 1, 8, None);
            let (limited, constrained) =
                detail_frame(closed(short), short, layout, PanelId::Overview, 1, 2, None);
            assert_eq!(one.height, 272.0);
            assert_eq!(two.height, 480.0);
            assert_eq!(many.height, two.height);
            if layout.is_rail() {
                assert_eq!(constrained.height, 250.0 - SHADOW_MARGIN);
                assert_eq!(expanded.size.height, frame.size.height);
                assert_eq!(constrained.inset, 32.0);
                assert_eq!(constrained.last_start, constrained.inset);
            } else {
                assert_eq!(constrained.height, 250.0 - PANEL_GAP - SHADOW_MARGIN);
                assert_eq!(
                    expanded.size.height,
                    layout::BAR_HEIGHT + two.height + PANEL_GAP + SHADOW_MARGIN
                );
                assert_eq!(limited.origin.y, short.origin.y);
            }
        }
    }

    #[test]
    fn a_rail_and_its_notch_tab_step_under_the_menu_bar_together() {
        let rail = label("a");
        let tab = tab_label("a");
        assert!(display_label_is_bar(&rail));
        assert!(!display_label_is_bar(&tab));
        // edge::aside sees one entry per display, the bar's label.
        let frame = Frame {
            x: 0.0,
            y: 0.0,
            width: 1512.0,
            height: 982.0,
        };
        let aside = edge::aside(None, (700.0, 981.0), [(rail.as_str(), frame)]);
        assert_eq!(aside, Some(rail.as_str()));
        assert!(steps_aside(&rail, aside));
        assert!(steps_aside(&tab, aside));
        assert!(!steps_aside(&tab_label("b"), aside));
        assert!(!steps_aside(&tab, None));
    }

    #[test]
    fn the_keyboard_goes_to_a_rails_notch_tab_where_its_workspaces_are() {
        let both = |label: &str| label == "bar-a" || label == "bar-a-tab";
        assert_eq!(keyboard_label("a", both).as_deref(), Some("bar-a-tab"));
        let bar_only = |label: &str| label == "bar-a";
        assert_eq!(keyboard_label("a", bar_only).as_deref(), Some("bar-a"));
        assert_eq!(keyboard_label("b", both), None);
    }

    #[test]
    fn the_keyboard_passes_between_a_rail_and_its_notch_tab() {
        assert_eq!(keyboard_sibling("bar-a-tab").as_deref(), Some("bar-a"));
        assert_eq!(keyboard_sibling("bar-a").as_deref(), Some("bar-a-tab"));
        assert_eq!(keyboard_sibling("main"), None);
        assert_eq!(keyboard_sibling("settings-tab"), None);
        assert_eq!(pass_start(true), "first");
        assert_eq!(pass_start(false), "last");
    }

    #[test]
    fn a_rail_and_its_notch_tab_combine_their_edges() {
        let rail = Reservation {
            top: Some(38),
            left: Some(48),
            ..Reservation::default()
        };
        let tab = Reservation {
            top: Some(44),
            ..Reservation::default()
        };
        assert_eq!(
            combine(rail, tab),
            Reservation {
                top: Some(44),
                left: Some(48),
                right: None
            }
        );
        assert_eq!(combine(Reservation::default(), rail), rail);
    }

    #[test]
    fn a_resigning_panel_finds_its_label_by_address() {
        let mut labels = Labels::default();
        labels.remember(0x10, "bar-a");
        labels.remember(0x20, "bar-b");
        assert_eq!(labels.get(0x10), Some("bar-a"));
        assert_eq!(labels.get(0x30), None);
        // A label recreated in a new window moves to the new address.
        labels.remember(0x30, "bar-a");
        assert_eq!(labels.get(0x10), None);
        assert_eq!(labels.get(0x30), Some("bar-a"));
        labels.forget("bar-b");
        assert_eq!(labels.get(0x20), None);
        assert_eq!(labels.get(0x30), Some("bar-a"));
    }

    #[test]
    fn a_reused_panel_gets_its_frame_even_when_the_target_is_unchanged() {
        let top = rect(0.0, 950.0);
        let moved = rect(0.0, 1400.0);
        // Shown and in place: nothing to do.
        assert!(!frame_stale(Some(top), top, top));
        // Parked, then reused for the same display: apply it again.
        assert!(frame_stale(None, top, top));
        // AppKit moved the window behind the cache's back.
        assert!(frame_stale(Some(top), moved, top));
        // The display moved.
        assert!(frame_stale(Some(top), top, moved));
    }

    #[test]
    fn only_one_monitor_exists_and_stopping_takes_it_once() {
        let mut monitoring = Monitoring::<u32>::default();
        assert_eq!(monitoring.stop(), None);
        assert_eq!(monitoring.start("bar-a".into(), 1), None);
        // Moving the keyboard to another bar replaces the first monitor.
        assert_eq!(monitoring.start("bar-b".into(), 2), Some(1));
        assert_eq!(monitoring.stop(), Some(("bar-b".into(), 2)));
        // A second release finds nothing to remove or announce.
        assert_eq!(monitoring.stop(), None);
    }

    #[test]
    fn hiding_one_bar_keeps_the_monitor_of_the_bar_with_the_keyboard() {
        let mut monitoring = Monitoring::<u32>::default();
        assert_eq!(monitoring.stop_for("bar-a"), None);
        monitoring.start("bar-a".into(), 1);
        assert_eq!(monitoring.stop_for("bar-b"), None);
        assert_eq!(monitoring.stop_for("bar-a"), Some(("bar-a".into(), 1)));
        assert_eq!(monitoring.stop_for("bar-a"), None);
    }
}
