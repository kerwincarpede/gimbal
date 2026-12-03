//! One AppKit panel and webview per display. AppKit work stays on the main thread.

use std::cell::RefCell;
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
    NSMainMenuWindowLevel, NSPanel, NSResponder, NSScreen, NSWindow, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDidActivateApplicationNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{
    NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint, NSRect, NSSize,
};
use tauri::{
    AppHandle, Emitter, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use super::layout::{self, Frame, Geometry, Layout, Reservation};
use super::settings::BarSettings;
use super::{Display, Snapshot, Workspaces, settings};

const STATE_CHANGED: &str = "bar://state-changed";
static VISIBLE: AtomicBool = AtomicBool::new(false);
/// Only `bar-focus` lets a bar take the keyboard, so a click never steals it.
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
    panels: BTreeMap<String, PanelState>,
}

#[derive(Clone, PartialEq)]
struct PanelState {
    display: Display,
    shown: bool,
    reservation: Reservation,
}

impl Registry {
    fn snapshot(&self, display: &Display) -> Snapshot {
        Snapshot {
            revision: self.revision,
            display: display.clone(),
            workspaces: self.workspaces.clone(),
        }
    }
}

#[derive(Default)]
struct Desktop {
    enabled: bool,
    settings: BarSettings,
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
    shown: bool,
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
    mouse: Retained<AnyObject>,
    activation: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

/// Whether a bar has the keyboard, so the manager can skip the release.
static HOLDING: AtomicBool = AtomicBool::new(false);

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
        NSEvent::removeMonitor(&held.mouse);
        NSWorkspace::sharedWorkspace()
            .notificationCenter()
            .removeObserver(AsRef::<AnyObject>::as_ref(&*held.activation));
    }
    Some(label)
}

/// Leaves AppKit's callback, then gives the keyboard back from the main thread.
fn defer_click_away() {
    if let Some(app) = APP.get().cloned() {
        tauri::async_runtime::spawn(async move {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || click_away(&handle));
        });
    }
}

/// Gives the keyboard back before a window or Workspace command runs. Does
/// nothing unless a bar has the keyboard.
pub(crate) fn release_keyboard() {
    if HOLDING.load(Ordering::Relaxed)
        && let Some(app) = APP.get()
    {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || click_away(&handle));
    }
}

/// Watches for a click in another app while `label` has the keyboard. Global
/// monitors only see events bound for other apps, so any hit means the user
/// clicked away.
fn start_monitor(label: &str) {
    stop_monitor();
    let handler = RcBlock::new(|_event: NonNull<NSEvent>| defer_click_away());
    let activated = RcBlock::new(|_notification: NonNull<NSNotification>| defer_click_away());
    // AppKit copies the block, so it lives until the monitor is removed.
    let mask =
        NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let Some(mouse) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &handler) else {
        return;
    };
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
fn click_away(app: &AppHandle) {
    if let Some(label) = stop_monitor() {
        give_back(app, &label);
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
        stop_monitor_for(&label);
        send_resigned(label);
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
    observe(app);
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
    }
    OBSERVER.with_borrow_mut(|slot| *slot = Some(observer));
}

fn apply(app: &AppHandle) {
    let revision = app.state::<State>().request.fetch_add(1, Ordering::Relaxed) + 1;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let saved = settings::load(&app);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if handle.state::<State>().request.load(Ordering::Relaxed) != revision {
                return;
            }
            let changed = DESKTOP.with_borrow_mut(|desktop| {
                if desktop.enabled == saved.enabled && desktop.settings == saved {
                    return false;
                }
                if desktop.enabled != saved.enabled {
                    desktop.closed.clear();
                }
                desktop.enabled = saved.enabled;
                desktop.settings = saved;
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

struct Screen {
    display: Display,
    name: String,
    frame: NSRect,
    reservation: Reservation,
    full_screen: bool,
}

fn screens(mtm: MainThreadMarker, saved: &BarSettings) -> Vec<Screen> {
    let screens = NSScreen::screens(mtm);
    let Some(primary) = screens.firstObject() else {
        return Vec::new();
    };
    let desktop_top = primary.frame().size.height;
    screens
        .iter()
        .filter_map(|screen| {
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
            let layout = Layout::resolve(&choice.layout, notch_height > 0.0);
            let to_frame = |rect: NSRect| Frame {
                x: rect.origin.x,
                y: rect.origin.y,
                width: rect.size.width,
                height: rect.size.height,
            };
            let Geometry { frame, reservation } = layout::geometry(
                layout,
                to_frame(full),
                to_frame(visible),
                notch_height,
                desktop_top,
            );
            let frame = NSRect::new(
                NSPoint::new(frame.x, frame.y),
                NSSize::new(frame.width, frame.height),
            );
            let full_screen = super::spaces::is_full_screen(&id);
            let display = Display {
                id,
                notch_width,
                notch_height,
                notch_offset,
                layout: layout.name(),
                narrow: layout::is_narrow(full.size.width),
                widgets: choice.widgets,
            };
            let name = screen.localizedName().to_string();
            Some(Screen {
                display,
                name,
                frame,
                reservation,
                full_screen,
            })
        })
        .collect()
}

/// Each connected display's id, name and whether it has a camera notch.
pub(super) fn connected(app: &AppHandle) -> Vec<(String, String, bool)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let sent = app.run_on_main_thread(move || {
        if let Some(mtm) = MainThreadMarker::new() {
            let found = screens(mtm, &BarSettings::default())
                .into_iter()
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

fn reconcile(app: &AppHandle, mtm: MainThreadMarker) {
    // Move the map out before calling AppKit or Tauri. Both can deliver
    // window events synchronously while a panel is shown or destroyed.
    let (enabled, saved, asleep, closed, mut previous, mut parked) =
        DESKTOP.with_borrow_mut(|desktop| {
            (
                desktop.enabled,
                desktop.settings.clone(),
                desktop.asleep,
                desktop.closed.clone(),
                std::mem::take(&mut desktop.panels),
                std::mem::take(&mut desktop.parked),
            )
        });

    let mut next = BTreeMap::new();
    if enabled {
        for Screen {
            display,
            frame,
            reservation,
            full_screen,
            ..
        } in screens(mtm, &saved)
        {
            let label = label(&display.id);
            if closed.contains(&label) {
                continue;
            }
            let shown = !asleep && !full_screen;
            let panel_state = PanelState {
                display,
                shown,
                reservation,
            };
            let (changed, is_new) = {
                let state = app.state::<State>();
                let mut registry = state.registry.lock().unwrap();
                let previous = registry.panels.insert(label.clone(), panel_state.clone());
                (previous.as_ref() != Some(&panel_state), previous.is_none())
            };
            let mut reused = false;
            let panel = previous
                .remove(&label)
                .or_else(|| parked.remove(&label).inspect(|_| reused = true))
                .or_else(|| create_panel(app, &label));
            let Some(mut panel) = panel else {
                remove_panel_state(app, &label);
                continue;
            };
            update_panel(&mut panel, frame, shown);
            if shown && (reused || changed && !is_new) {
                let state = app.state::<State>();
                let snapshot = {
                    let mut registry = state.registry.lock().unwrap();
                    registry.revision += 1;
                    registry.snapshot(&panel_state.display)
                };
                let _ = app.emit_to(&label, STATE_CHANGED, snapshot);
            }
            next.insert(label, panel);
        }
    }
    for (label, mut panel) in previous {
        remove_panel_state(app, &label);
        hide(&mut panel);
        parked.insert(label, panel);
    }
    DESKTOP.with_borrow_mut(|desktop| {
        desktop.panels = next;
        desktop.parked = parked;
    });
    update_reservations(app);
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
    if let Some(native) = native(&window)
        && convert(native)
    {
        let address = std::ptr::from_ref(native).addr();
        LABELS.with_borrow_mut(|labels| labels.remember(address, label));
        return Some(Panel {
            window,
            frame: None,
            shown: false,
        });
    }
    remove_panel_state(app, label);
    // The class was not swapped, so this window is safe to destroy.
    let _ = window.destroy();
    None
}

/// Takes a panel off screen without tearing its window down. The cached frame
/// is dropped so a reused panel always gets its frame applied before showing.
fn hide(panel: &mut Panel) {
    // A parked panel must not stay key or keyable.
    KEYABLE.store(false, Ordering::Relaxed);
    stop_monitor_for(panel.window.label());
    if let Some(window) = native(&panel.window) {
        window.orderOut(None);
    }
    // Reset the page even if the panel was not key, so a reused bar never
    // comes back with its outline on.
    send_resigned(panel.window.label().to_owned());
    panel.shown = false;
    panel.frame = None;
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
    window.setLevel(NSMainMenuWindowLevel - 1);
    window.setHidesOnDeactivate(false);
    true
}

fn update_panel(panel: &mut Panel, frame: NSRect, shown: bool) {
    let Some(window) = native(&panel.window) else {
        return;
    };
    if frame_stale(panel.frame, window.frame(), frame) {
        window.setFrame_display(frame, shown);
        panel.frame = Some(frame);
    }
    if panel.shown != shown {
        if shown {
            window.orderFrontRegardless();
        } else {
            KEYABLE.store(false, Ordering::Relaxed);
            stop_monitor_for(panel.window.label());
            window.orderOut(None);
            send_resigned(panel.window.label().to_owned());
        }
        panel.shown = shown;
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
    let target = on_main(app, |mtm| {
        let wanted = NSScreen::mainScreen(mtm)
            .and_then(|screen| crate::workspace::screen_number(&screen))
            .and_then(crate::workspace::display_uuid)
            .map(|id| label(&id));
        DESKTOP.with_borrow(|desktop| {
            let panel = wanted
                .as_ref()
                .and_then(|label| desktop.panels.get(label))
                .filter(|panel| panel.shown)
                .or_else(|| desktop.panels.values().find(|panel| panel.shown))?;
            let window = native(&panel.window)?;
            KEYABLE.store(true, Ordering::Relaxed);
            window.makeKeyWindow();
            // Only this call may make a bar key: once it is, nothing else can.
            KEYABLE.store(false, Ordering::Relaxed);
            let label = panel.window.label().to_owned();
            // Replaces the monitor of any bar that had the keyboard before.
            start_monitor(&label);
            Some(label)
        })
    })?;
    let label = target.ok_or("No Workspace bar is showing.")?;
    app.emit_to(label, super::FOCUS_EVENT, ())
        .map_err(|error| error.to_string())
}

/// Takes the keyboard back from the bar so the app in front has it again.
pub(super) fn release(app: &AppHandle, label: &str) {
    let label = label.to_owned();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        stop_monitor_for(&label);
        give_back(&handle, &label);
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

pub(super) fn snapshot(app: &AppHandle, label: &str) -> Option<Snapshot> {
    let state = app.state::<State>();
    let registry = state.registry.lock().unwrap();
    let panel = registry.panels.get(label)?;
    Some(registry.snapshot(&panel.display))
}

fn remove_panel_state(app: &AppHandle, label: &str) -> bool {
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
    remove_panel_state(app, label);
    if let Some(mut panel) = panel {
        hide(&mut panel);
        DESKTOP.with_borrow_mut(|desktop| desktop.parked.insert(label.to_owned(), panel));
    }
    update_reservations(app);
}

/// A hidden bar keeps its space so windows stay put through full screen and
/// sleep; only a bar that is closed or disabled, and so absent, releases it.
fn reservations(panels: &BTreeMap<String, PanelState>) -> (BTreeMap<String, Reservation>, bool) {
    let reserved = panels
        .values()
        .map(|panel| (panel.display.id.clone(), panel.reservation))
        .collect();
    (reserved, panels.values().any(|panel| panel.shown))
}

fn update_reservations(app: &AppHandle) {
    let state = app.state::<State>();
    let (reservations, visible) = reservations(&state.registry.lock().unwrap().panels);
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

/// Sends the latest changed Workspace state to panels that are still visible.
pub(crate) fn publish(app: &AppHandle, workspaces: Workspaces) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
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
                .map(|(label, panel)| (label.clone(), registry.snapshot(&panel.display)))
                .collect::<Vec<_>>()
        };
        for (label, snapshot) in snapshots {
            let _ = handle.emit_to(label, STATE_CHANGED, snapshot);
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
            narrow: false,
            widgets: Vec::new(),
        };
        (
            label(id),
            PanelState {
                display,
                shown,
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

    fn rect(x: f64, y: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(1512.0, layout::BAR_HEIGHT))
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
