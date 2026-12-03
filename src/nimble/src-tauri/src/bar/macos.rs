//! One AppKit panel and webview per display. AppKit work stays on the main thread.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    Mutex, RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, sel,
};
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSMainMenuWindowLevel, NSPanel,
    NSResponder, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize};
use tauri::{
    AppHandle, Emitter, Listener, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

use super::{Display, Snapshot, Workspaces, settings};

const HEIGHT: f64 = 32.0;
const STATE_CHANGED: &str = "bar://state-changed";
static VISIBLE: AtomicBool = AtomicBool::new(false);
static RESERVATIONS: RwLock<BTreeMap<String, i32>> = RwLock::new(BTreeMap::new());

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
    bottom: i32,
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
    asleep: bool,
    closed: BTreeSet<String>,
    panels: BTreeMap<String, Panel>,
}

struct Panel {
    window: WebviewWindow,
    frame: NSRect,
    shown: bool,
}

thread_local! {
    static DESKTOP: RefCell<Desktop> = RefCell::default();
    static OBSERVER: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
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
            false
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
        let enabled = settings::load(&app).enabled;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if handle.state::<State>().request.load(Ordering::Relaxed) != revision {
                return;
            }
            let changed = DESKTOP.with_borrow_mut(|desktop| {
                if desktop.enabled == enabled {
                    return false;
                }
                desktop.enabled = enabled;
                desktop.closed.clear();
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

fn screens(mtm: MainThreadMarker) -> Vec<(Display, NSRect, i32, bool)> {
    let screens = NSScreen::screens(mtm);
    let Some(primary) = screens.firstObject() else {
        return Vec::new();
    };
    let desktop_top = primary.frame().size.height;
    screens
        .iter()
        .filter_map(|screen| {
            let id = crate::workspace::display_uuid(crate::workspace::screen_number(&screen)?)?;
            let mut frame = screen.frame();
            let notch_height = if objc2::available!(macos = 12.0) {
                screen.safeAreaInsets().top
            } else {
                0.0
            };
            let (notch_width, notch_offset) = if notch_height > 0.0 {
                let left = screen.auxiliaryTopLeftArea().size.width;
                let right = screen.auxiliaryTopRightArea().size.width;
                (
                    (frame.size.width - left - right).max(0.0),
                    (left - right) / 2.0,
                )
            } else {
                (0.0, 0.0)
            };
            let height = HEIGHT.max(notch_height);
            frame.origin.y += frame.size.height - height;
            frame.size.height = height;
            let full_screen = super::spaces::is_full_screen(&id);
            let display = Display {
                id,
                notch_width,
                notch_height,
                notch_offset,
            };
            let bottom = (desktop_top - frame.origin.y).ceil() as i32;
            Some((display, frame, bottom, full_screen))
        })
        .collect()
}

fn reconcile(app: &AppHandle, mtm: MainThreadMarker) {
    // Move the map out before calling AppKit or Tauri. Both can deliver
    // window events synchronously while a panel is shown or destroyed.
    let (enabled, asleep, closed, mut previous) = DESKTOP.with_borrow_mut(|desktop| {
        (
            desktop.enabled,
            desktop.asleep,
            desktop.closed.clone(),
            std::mem::take(&mut desktop.panels),
        )
    });
    let mut next = BTreeMap::new();
    if enabled {
        for (display, frame, bottom, full_screen) in screens(mtm) {
            let label = label(&display.id);
            if closed.contains(&label) {
                continue;
            }
            let shown = !asleep && !full_screen;
            let panel_state = PanelState {
                display,
                shown,
                bottom,
            };
            let (changed, is_new) = {
                let state = app.state::<State>();
                let mut registry = state.registry.lock().unwrap();
                let previous = registry.panels.insert(label.clone(), panel_state.clone());
                (previous.as_ref() != Some(&panel_state), previous.is_none())
            };
            let panel = previous
                .remove(&label)
                .or_else(|| create_panel(app, &label));
            let Some(mut panel) = panel else {
                remove_panel_state(app, &label);
                continue;
            };
            update_panel(&mut panel, frame, shown);
            if shown && changed && !is_new {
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
    for (label, panel) in previous {
        remove_panel_state(app, &label);
        let _ = panel.window.destroy();
    }
    DESKTOP.with_borrow_mut(|desktop| desktop.panels = next);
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
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        return Some(Panel {
            window,
            frame,
            shown: false,
        });
    }
    remove_panel_state(app, label);
    let _ = window.destroy();
    None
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
    if panel.frame != frame {
        window.setFrame_display(frame, shown);
        panel.frame = frame;
    }
    if panel.shown != shown {
        if shown {
            window.orderFrontRegardless();
        } else {
            window.orderOut(None);
        }
        panel.shown = shown;
    }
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
    if label.starts_with("bar-") && remove_panel_state(app, label) {
        DESKTOP.with_borrow_mut(|desktop| {
            desktop.panels.remove(label);
            desktop.closed.insert(label.to_owned());
        });
        update_reservations(app);
    }
}

fn update_reservations(app: &AppHandle) {
    let state = app.state::<State>();
    let (reservations, visible) = {
        let registry = state.registry.lock().unwrap();
        // A hidden bar keeps its space so windows stay put through full
        // screen and sleep; only closing or disabling it releases the row.
        let reservations: BTreeMap<_, _> = registry
            .panels
            .values()
            .map(|panel| (panel.display.id.clone(), panel.bottom))
            .collect();
        (
            reservations,
            registry.panels.values().any(|panel| panel.shown),
        )
    };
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

/// The bottom edge of the visible bar in top-left desktop coordinates.
pub(super) fn reserved_top(id: &str) -> Option<i32> {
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
