//! Follows the focused window on macOS through Accessibility notifications.
//!
//! One thread keeps an `AXObserver` on the frontmost app and runs its run
//! loop in short slices. Between slices it checks which app is frontmost and
//! moves the observer when that changes; every focus, move, resize,
//! minimise or close notification reads the focused window again and
//! reports it. A burst of moves or resizes counts as a drag until the window
//! has been still for [`DRAG_QUIET`]. While the mouse button is down the
//! focused window's frame is read every slice, so the mark keeps up with a
//! drag that Accessibility reports late. A second observer on the Dock hears
//! Mission Control, App Exposé and Show Desktop open and close.

use std::{
    cell::RefCell,
    ffi::c_void,
    ptr,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_foundation::{
    base::{CFType, CFTypeID, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
};
use core_graphics::{
    event::{
        CGEvent, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
        CGEventType, CallbackResult,
    },
    event_source::{CGEventSource, CGEventSourceStateID},
    geometry::{CGPoint, CGSize},
};
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSScreen, NSWindow, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use tauri::{AppHandle, Runtime, WebviewWindow};

use super::{Focused, Rect};

type AxObserverCallback = unsafe extern "C" fn(CFTypeRef, CFTypeRef, CFStringRef, *mut c_void);
type AxGetWindow = unsafe extern "C" fn(CFTypeRef, *mut u32) -> i32;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, data: *mut c_void) -> bool;
    fn AXObserverCreate(pid: i32, callback: AxObserverCallback, observer: *mut CFTypeRef) -> i32;
    fn AXObserverAddNotification(
        observer: CFTypeRef,
        element: CFTypeRef,
        notification: CFStringRef,
        refcon: *mut c_void,
    ) -> i32;
    fn AXObserverGetRunLoopSource(observer: CFTypeRef) -> CFTypeRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: CFStringRef;
    // Typed as leader::hyper and leader::input declare them, so the
    // declarations never clash.
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
    fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

/// `kAXValueCGPointType` and `kAXValueCGSizeType`.
const POSITION: u32 = 1;
const SIZE: u32 = 2;
/// How long one run-loop slice lasts before the frontmost app is checked.
const SLICE: f64 = 0.03;
/// A slice while the mouse button is down, under a frame at 120 Hz, so the
/// mark follows a drag closely.
const FOLLOW_SLICE: f64 = 0.004;
/// How often a window followed from the mouse is checked against the app.
const FOLLOW_CHECK: Duration = Duration::from_millis(100);
/// How far a window's frame, as the app reports it, may lag the mouse and
/// still count as moving with it.
const FOLLOW_TOLERANCE: f64 = 160.0;
/// A press this close to a window's top edge resizes it rather than moves it.
const RESIZE_EDGE: f64 = 6.0;
/// The band at the top of a window that a press can drag it by: the title
/// bar and a unified toolbar.
const TITLE_BAND: f64 = 60.0;
/// How often the Dock is looked for again, in case it restarted.
const DOCK_CHECK: Duration = Duration::from_secs(2);
/// `kCGEventSourceStateCombinedSessionState` and `kCGMouseButtonLeft`.
const COMBINED_SESSION: i32 = 0;
const LEFT_BUTTON: u32 = 0;
/// How long a window must stay still before a drag counts as over.
const DRAG_QUIET: Duration = Duration::from_millis(250);
/// How long one Accessibility call may wait for a busy app.
const TIMEOUT: f32 = 0.25;

/// The notifications that may change the focused window or its frame.
const APP_NOTIFICATIONS: [&str; 8] = [
    "AXFocusedWindowChanged",
    "AXMainWindowChanged",
    "AXWindowMoved",
    "AXWindowResized",
    "AXWindowMiniaturized",
    "AXWindowDeminiaturized",
    "AXApplicationHidden",
    "AXApplicationShown",
];

/// The Dock's notifications as Mission Control, App Exposé or Show Desktop
/// opens, and as it closes.
const DOCK_NOTIFICATIONS: [&str; 4] = [
    "AXExposeShowAllWindows",
    "AXExposeShowFrontWindows",
    "AXExposeShowDesktop",
    "AXExposeExit",
];

/// The title-bar drag the main thread follows straight from the mouse's
/// events, moving the mark's window in the same instant; `None` when no
/// window is being dragged that way.
static GLUED: Mutex<Option<Grab>> = Mutex::new(None);
/// The mark's own NSWindow, for the main thread's mouse tap; `0` until it
/// is first placed. The window is only ever hidden, never released.
static MARK_WINDOW: AtomicUsize = AtomicUsize::new(0);
/// Whether the main thread's mouse tap is listening.
static TAP_READY: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The main thread's mouse tap, kept for as long as Nimble runs.
    static TAP: RefCell<Option<CGEventTap<'static>>> = const { RefCell::new(None) };
}

/// The running tracker's generation; `0` when none runs. A tracker thread
/// ends when the generation is no longer its own.
static RUNNING: AtomicU64 = AtomicU64::new(0);
static NEXT: Mutex<u64> = Mutex::new(0);

#[derive(Debug, Default, PartialEq)]
struct Events {
    changed: bool,
    moved: bool,
    /// Mission Control or another overview opened (`true`) or closed.
    overview: Option<bool>,
}

impl Events {
    /// Takes in one notification by name.
    fn hear(&mut self, name: &str) {
        match name {
            "AXExposeExit" => self.overview = Some(false),
            name if name.starts_with("AXExposeShow") => self.overview = Some(true),
            name => {
                self.changed = true;
                self.moved |= matches!(name, "AXWindowMoved" | "AXWindowResized");
            }
        }
    }
}

thread_local! {
    /// What the observer callback saw since the tracker last looked.
    static EVENTS: RefCell<Events> = RefCell::new(Events::default());
}

/// Accessibility is always there on macOS; without permission the tracker
/// simply finds no focused window.
pub(super) fn supported() -> bool {
    true
}

/// Starts following the focused window, unless already following it.
pub(super) fn start<R: Runtime>(app: AppHandle<R>) {
    let generation = {
        let mut next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
        if RUNNING.load(Ordering::SeqCst) != 0 {
            return;
        }
        *next += 1;
        RUNNING.store(*next, Ordering::SeqCst);
        *next
    };
    let spawned = std::thread::Builder::new()
        .name("nimble-highlight".into())
        .spawn(move || track(&app, generation));
    if spawned.is_err() {
        let _ = RUNNING.compare_exchange(generation, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Stops following the focused window; the tracker removes its observer and
/// ends within one run-loop slice.
pub(super) fn stop() {
    let _next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
    RUNNING.store(0, Ordering::SeqCst);
}

/// Whether a drag is under way, from the times windows moved.
#[derive(Debug, Default)]
struct Drag {
    last_move: Option<Instant>,
}

impl Drag {
    /// A window moved or resized at `now`: `Some(true)` when this starts a drag.
    fn moved(&mut self, now: Instant) -> Option<bool> {
        let started = self.last_move.is_none();
        self.last_move = Some(now);
        started.then_some(true)
    }

    /// Time passed: `Some(false)` when the drag just ended.
    fn tick(&mut self, now: Instant) -> Option<bool> {
        let last = self.last_move?;
        (now.duration_since(last) >= DRAG_QUIET).then(|| {
            self.last_move = None;
            false
        })
    }
}

/// A press on the focused window's title bar. A window dragged by it moves
/// point for point with the mouse, so once the app confirms that it moved
/// that way, its frame comes from the mouse alone. That keeps the mark with
/// the window, where asking a busy app at every step leaves it behind.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grab {
    /// The window's frame and the mouse when the button went down.
    rect: Rect,
    mouse: (f64, f64),
    /// The app has confirmed the window moves with the mouse.
    following: bool,
    checked: Option<Instant>,
}

impl Grab {
    /// A press at `mouse` that could drag the window at `rect` by its title.
    fn new(rect: Rect, mouse: (f64, f64)) -> Option<Self> {
        let (x, y) = mouse;
        (x >= rect.x
            && x <= rect.x + rect.width
            && y >= rect.y + RESIZE_EDGE
            && y <= rect.y + TITLE_BAND.min(rect.height))
        .then_some(Self {
            rect,
            mouse,
            following: false,
            checked: None,
        })
    }

    /// Where the window is with the mouse at `mouse`.
    fn predict(&self, mouse: (f64, f64)) -> Rect {
        Rect {
            x: self.rect.x + mouse.0 - self.mouse.0,
            y: self.rect.y + mouse.1 - self.mouse.1,
            ..self.rect
        }
    }

    /// Whether a fresh check against the app is due.
    fn due(&self, now: Instant) -> bool {
        !self.following
            || self
                .checked
                .is_none_or(|at| now.duration_since(at) >= FOLLOW_CHECK)
    }

    /// Takes the frame the app reports at `now`: true while the mouse
    /// explains it. A change of size is a resize, never followed.
    fn confirm(&mut self, read: Rect, mouse: (f64, f64), now: Instant) -> bool {
        self.checked = Some(now);
        if read.width != self.rect.width || read.height != self.rect.height {
            self.following = false;
        } else if read != self.rect {
            let expected = self.predict(mouse);
            self.following = (read.x - expected.x).abs() <= FOLLOW_TOLERANCE
                && (read.y - expected.y).abs() <= FOLLOW_TOLERANCE;
        }
        self.following
    }
}

/// An observer on one app, added to this thread's run loop.
struct Observer {
    pid: i32,
    observer: CFType,
    source: CFTypeRef,
    run_loop: CFTypeRef,
}

impl Observer {
    fn new(pid: i32, notifications: &[&str]) -> Option<Self> {
        let mut observer: CFTypeRef = ptr::null();
        // SAFETY: The callback matches AXObserverCallback and the out
        // pointer is local.
        let created = unsafe { AXObserverCreate(pid, on_notification, &raw mut observer) };
        if created != 0 || observer.is_null() {
            return None;
        }
        // SAFETY: A successful create returns an owned observer.
        let observer = unsafe { CFType::wrap_under_create_rule(observer) };
        let element = app_element(pid)?;
        for name in notifications {
            let name = CFString::new(name);
            // SAFETY: Both are live AX objects; no refcon is used.
            unsafe {
                AXObserverAddNotification(
                    observer.as_CFTypeRef(),
                    element.as_CFTypeRef(),
                    name.as_concrete_TypeRef(),
                    ptr::null_mut(),
                );
            }
        }
        // SAFETY: The observer is live; the source follows the get rule and
        // lives as long as the observer.
        let (source, run_loop) = unsafe {
            let source = AXObserverGetRunLoopSource(observer.as_CFTypeRef());
            let run_loop = CFRunLoopGetCurrent() as CFTypeRef;
            if !source.is_null() {
                CFRunLoopAddSource(run_loop, source, kCFRunLoopDefaultMode);
            }
            (source, run_loop)
        };
        Some(Self {
            pid,
            observer,
            source,
            run_loop,
        })
    }

    /// Also hears the focused window closing, which only that window reports.
    fn watch_window(&self, window: &CFType) {
        let name = CFString::new("AXUIElementDestroyed");
        // SAFETY: Both are live AX objects; adding twice only returns an error.
        unsafe {
            AXObserverAddNotification(
                self.observer.as_CFTypeRef(),
                window.as_CFTypeRef(),
                name.as_concrete_TypeRef(),
                ptr::null_mut(),
            );
        }
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        if !self.source.is_null() {
            // SAFETY: The source was added to this run loop on this thread.
            unsafe { CFRunLoopRemoveSource(self.run_loop, self.source, kCFRunLoopDefaultMode) };
        }
    }
}

unsafe extern "C" fn on_notification(
    _observer: CFTypeRef,
    _element: CFTypeRef,
    notification: CFStringRef,
    _refcon: *mut c_void,
) {
    if notification.is_null() {
        return;
    }
    // SAFETY: Accessibility passes a live CFString it keeps for the call.
    let name = unsafe { CFString::wrap_under_get_rule(notification) }.to_string();
    let _ = EVENTS.try_with(|events| events.borrow_mut().hear(&name));
}

fn track<R: Runtime>(app: &AppHandle<R>, generation: u64) {
    let _ = app.run_on_main_thread(listen_for_drags);
    let mut observer: Option<Observer> = None;
    let mut dock: Option<Observer> = None;
    let mut dock_checked: Option<Instant> = None;
    let mut overview = false;
    let mut drag = Drag::default();
    let mut last: Option<Option<Focused>> = None;
    // The focused window's element, to read its frame during a drag.
    let mut element: Option<CFType> = None;
    let mut grab: Option<Grab> = None;
    let mut was_pressed = false;
    while RUNNING.load(Ordering::SeqCst) == generation {
        let pid = frontmost_pid();
        let mut changed = false;
        if observer.as_ref().map(|o| o.pid) != pid {
            observer = pid
                .filter(|_| trusted())
                .and_then(|pid| Observer::new(pid, &APP_NOTIFICATIONS));
            changed = true;
        }
        if dock_checked.is_none_or(|at| at.elapsed() >= DOCK_CHECK) {
            dock_checked = Some(Instant::now());
            let found = dock_pid();
            if dock.as_ref().map(|o| o.pid) != found {
                dock = found
                    .filter(|_| trusted())
                    .and_then(|pid| Observer::new(pid, &DOCK_NOTIFICATIONS));
            }
        }
        let pressed = mouse_down();
        let slice = if pressed && element.is_some() {
            FOLLOW_SLICE
        } else {
            SLICE
        };
        // SAFETY: Runs this thread's own run loop for one short slice.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode as *const c_void, slice, 0) };
        let mut events = EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()));
        if let Some(open) = events.overview
            && open != overview
        {
            overview = open;
            super::report_overview(app, open);
            // Leaving it may have chosen another window.
            changed |= !open;
        }
        // A drag reports its moves late or only at its end, so while the
        // button is down the frame is followed directly: from the mouse
        // once the window is seen to move with it, or else read each slice.
        let mouse = mouse_location();
        if !pressed {
            grab = None;
        } else if !was_pressed {
            grab = last
                .as_ref()
                .and_then(Option::as_ref)
                .zip(mouse)
                .and_then(|(focused, mouse)| Grab::new(focused.rect, mouse));
        }
        was_pressed = pressed;
        if pressed
            && !(changed || events.changed)
            && let (Some(window), Some(Some(before))) = (element.as_ref(), last.as_ref())
            && let Some(rect) = follow(window, grab.as_mut(), mouse)
            && rect != before.rect
        {
            let moved = Focused {
                rect,
                ..before.clone()
            };
            // Stop the glide before the first move, so it never trails.
            if let Some(dragging) = drag.moved(Instant::now()) {
                super::report_drag(app, dragging);
            }
            super::report(app, Some(moved.clone()));
            last = Some(Some(moved));
            events.moved = true;
        }
        // Once the window is known to move with the mouse, the main thread
        // moves the mark's window on each of the mouse's own events.
        let glued =
            grab.filter(|grab| pressed && grab.following && TAP_READY.load(Ordering::SeqCst));
        let was_glued = {
            let mut current = GLUED.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *current, glued).is_some()
        };
        if was_glued && glued.is_none() {
            super::release_mark(app);
        }
        let now = Instant::now();
        if events.moved
            && let Some(dragging) = drag.moved(now)
        {
            super::report_drag(app, dragging);
        } else if !events.moved
            && let Some(dragging) = drag.tick(now)
        {
            super::report_drag(app, dragging);
            changed = true;
        }
        if !(changed || events.changed) {
            continue;
        }
        let found = pid.and_then(|pid| focused_window(pid, observer.as_ref()));
        element = found.as_ref().map(|(_, window)| window.clone());
        let focused = found.map(|(focused, _)| focused);
        if last.as_ref() != Some(&focused) {
            super::report(app, focused.clone());
            last = Some(focused);
        }
    }
    if drag.last_move.is_some() {
        super::report_drag(app, false);
    }
    *GLUED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if overview {
        super::report_overview(app, false);
    }
}

/// The focused window's frame during a press: predicted from the mouse
/// while it is known to move with it, and read from the app otherwise.
fn follow(window: &CFType, grab: Option<&mut Grab>, mouse: Option<(f64, f64)>) -> Option<Rect> {
    let now = Instant::now();
    match (grab, mouse) {
        (Some(grab), Some(mouse)) if !grab.due(now) => Some(grab.predict(mouse)),
        (Some(grab), Some(mouse)) => {
            let read = frame(window)?;
            Some(if grab.confirm(read, mouse, now) {
                grab.predict(mouse)
            } else {
                read
            })
        }
        _ => frame(window),
    }
}

/// The mouse in top-left global points, as Accessibility gives frames.
fn mouse_location() -> Option<(f64, f64)> {
    let source = CGEventSource::new(CGEventSourceStateID::CombinedSessionState).ok()?;
    let point = CGEvent::new(source).ok()?.location();
    Some((point.x, point.y))
}

/// Puts the mark's own window at `frame`, in top-left global points, or
/// hides it. AppKit moves it as it moves any window, so it keeps up with the
/// window it marks without the page drawing anything. Runs on the main
/// thread.
pub(super) fn place_mark<R: Runtime>(window: &WebviewWindow<R>, frame: Option<Rect>, glide: bool) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(pointer) = window.ns_window() else {
        return;
    };
    if pointer.is_null() {
        return;
    }
    // SAFETY: Tauri returns the live NSWindow of this webview window, and
    // this runs on the main thread.
    let ns: &NSWindow = unsafe { &*pointer.cast::<NSWindow>() };
    MARK_WINDOW.store(pointer as usize, Ordering::SeqCst);
    let Some(frame) = frame else {
        ns.orderOut(None);
        return;
    };
    // The mouse's own events move it during a title-bar drag; a placement
    // from the tracker would only be older.
    if GLUED.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return;
    }
    let Some(primary) = NSScreen::screens(mtm).firstObject() else {
        return;
    };
    let rect = appkit_frame(frame, primary.frame().size.height);
    ns.setFrame_display_animate(rect, true, glide);
    if !ns.isVisible() {
        ns.orderFrontRegardless();
    }
}

/// Listens, on the main thread, to the mouse dragging: while a window is
/// dragged by its title bar, each event moves the mark's window to match at
/// once, with no thread or page in between. Listening only; nothing is
/// changed or kept.
fn listen_for_drags() {
    if TAP.with_borrow(Option::is_some) {
        return;
    }
    let Ok(tap) = CGEventTap::new(
        CGEventTapLocation::Session,
        CGEventTapPlacement::TailAppendEventTap,
        CGEventTapOptions::ListenOnly,
        vec![CGEventType::LeftMouseDragged],
        |_proxy, event_type, event| {
            if matches!(
                event_type,
                CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
            ) {
                TAP.with_borrow(|tap| {
                    if let Some(tap) = tap {
                        tap.enable();
                    }
                });
            } else {
                let point = event.location();
                follow_mouse((point.x, point.y));
            }
            CallbackResult::Keep
        },
    ) else {
        return;
    };
    let Ok(source) = tap.mach_port().create_runloop_source(0) else {
        return;
    };
    // SAFETY: Reads a constant CoreFoundation mode name.
    CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
    tap.enable();
    TAP.with_borrow_mut(|slot| *slot = Some(tap));
    TAP_READY.store(true, Ordering::SeqCst);
}

/// Moves the mark's window with the mouse at `mouse`, during a title-bar
/// drag. Runs on the main thread, from the mouse tap.
fn follow_mouse(mouse: (f64, f64)) {
    let Some(grab) = *GLUED.lock().unwrap_or_else(|e| e.into_inner()) else {
        return;
    };
    let pointer = MARK_WINDOW.load(Ordering::SeqCst);
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    if pointer == 0 {
        return;
    }
    let Some(primary) = NSScreen::screens(mtm).firstObject() else {
        return;
    };
    // SAFETY: The mark's NSWindow lives as long as Nimble (it is only ever
    // hidden), and this runs on the main thread.
    let ns: &NSWindow = unsafe { &*(pointer as *const NSWindow) };
    let frame = super::around(grab.predict(mouse));
    ns.setFrame_display(appkit_frame(frame, primary.frame().size.height), false);
}

/// A top-left frame as AppKit's, whose origin is the bottom left of the
/// primary display.
fn appkit_frame(frame: Rect, primary_height: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, primary_height - frame.y - frame.height),
        NSSize::new(frame.width, frame.height),
    )
}

/// Whether the left mouse button is down, as while dragging a window.
fn mouse_down() -> bool {
    // SAFETY: Reads the session's button state; no preconditions.
    unsafe { CGEventSourceButtonState(COMBINED_SESSION, LEFT_BUTTON) }
}

/// The Dock's process, which runs Mission Control.
fn dock_pid() -> Option<i32> {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
            "com.apple.dock",
        ))
        .iter()
        .map(|app| app.processIdentifier())
        .find(|pid| *pid > 0)
    })
}

fn trusted() -> bool {
    // SAFETY: Reads this process's Accessibility permission.
    unsafe { AXIsProcessTrusted() }
}

fn frontmost_pid() -> Option<i32> {
    autoreleasepool(|_| {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| app.processIdentifier())
    })
}

fn bundle_id(pid: i32) -> String {
    autoreleasepool(|_| {
        NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
            .and_then(|app| app.bundleIdentifier())
            .map(|id| id.to_string())
            .unwrap_or_default()
    })
}

fn app_element(pid: i32) -> Option<CFType> {
    // SAFETY: Creates an owned AX element for the process.
    let element = unsafe { AXUIElementCreateApplication(pid) };
    if element.is_null() {
        return None;
    }
    // SAFETY: A non-null create result is owned.
    let element = unsafe { CFType::wrap_under_create_rule(element) };
    // SAFETY: The element is live.
    unsafe { AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), TIMEOUT) };
    Some(element)
}

fn attribute(element: &CFType, name: &str) -> Option<CFType> {
    let name = CFString::new(name);
    let mut value = ptr::null();
    // SAFETY: element is an Accessibility object; the API fills a live out pointer.
    let result = unsafe {
        AXUIElementCopyAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut value,
        )
    };
    // SAFETY: A non-null copy result is owned.
    (result == 0 && !value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

fn flag(element: &CFType, name: &str) -> bool {
    attribute(element, name)
        .and_then(|value| value.downcast::<CFBoolean>())
        .is_some_and(bool::from)
}

fn geometry<T: Default>(element: &CFType, name: &str, kind: u32) -> Option<T> {
    let value = attribute(element, name)?;
    let mut data = T::default();
    // SAFETY: Each kind is paired with its CGPoint or CGSize output, and only
    // an AXValue is passed to AXValueGetValue.
    let read = unsafe {
        value.type_of() == AXValueGetTypeID()
            && AXValueGetValue(value.as_CFTypeRef(), kind, (&raw mut data).cast())
    };
    read.then_some(data)
}

/// The window server's number for an Accessibility window, from a private
/// call that may be missing on some macOS versions.
fn window_number(element: &CFType) -> Option<u32> {
    static GET: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let found = *GET.get_or_init(|| {
        // SAFETY: dlsym searches the loaded images for a NUL-terminated name.
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"_AXUIElementGetWindow".as_ptr()) as usize }
    });
    if found == 0 {
        return None;
    }
    // SAFETY: The symbol is `_AXUIElementGetWindow`, of this type.
    let get: AxGetWindow = unsafe { std::mem::transmute::<usize, AxGetWindow>(found) };
    let mut number = 0u32;
    // SAFETY: The element is a live AX window and the out pointer is local.
    (unsafe { get(element.as_CFTypeRef(), &raw mut number) } == 0 && number != 0).then_some(number)
}

fn text(element: &CFType, name: &str) -> Option<String> {
    attribute(element, name)
        .and_then(|value| value.downcast::<CFString>())
        .map(|value| value.to_string())
}

/// Whether a window with this role and subrole gets a mark: an app's own
/// windows do, but not dialogs, alerts, system prompts, panels or sheets.
/// A window that names no subrole is taken as a standard one.
fn markable(role: Option<&str>, subrole: Option<&str>) -> bool {
    role.is_none_or(|role| role == "AXWindow")
        && subrole.is_none_or(|subrole| subrole == "AXStandardWindow")
}

/// The window's frame, read again.
fn frame(window: &CFType) -> Option<Rect> {
    let origin: CGPoint = geometry(window, "AXPosition", POSITION)?;
    let size: CGSize = geometry(window, "AXSize", SIZE)?;
    window_rect(origin, size)
}

/// The focused window of the app `pid` and its element, or none when it
/// has no visible window to mark.
fn focused_window(pid: i32, observer: Option<&Observer>) -> Option<(Focused, CFType)> {
    let element = app_element(pid)?;
    if flag(&element, "AXHidden") {
        return None;
    }
    let window =
        attribute(&element, "AXFocusedWindow").or_else(|| attribute(&element, "AXMainWindow"))?;
    if flag(&window, "AXMinimized") {
        return None;
    }
    if let Some(observer) = observer {
        observer.watch_window(&window);
    }
    let role = text(&window, "AXRole");
    let subrole = text(&window, "AXSubrole");
    if !markable(role.as_deref(), subrole.as_deref()) {
        return None;
    }
    let rect = frame(&window)?;
    let focused = Focused {
        rect,
        app: bundle_id(pid),
        title: text(&window, "AXTitle").unwrap_or_default(),
        full_screen: flag(&window, "AXFullScreen"),
        pid: pid as u32,
        window: window_number(&window).map_or(0, u64::from),
    };
    Some((focused, window))
}

/// The window's frame in top-left global points, or none for an empty one.
fn window_rect(origin: CGPoint, size: CGSize) -> Option<Rect> {
    (size.width > 0.0 && size.height > 0.0).then_some(Rect {
        x: origin.x,
        y: origin.y,
        width: size.width,
        height: size.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_of_moves_is_one_drag_that_ends_after_a_quiet_spell() {
        let start = Instant::now();
        let mut drag = Drag::default();
        assert_eq!(drag.tick(start), None);
        assert_eq!(drag.moved(start), Some(true));
        assert_eq!(drag.moved(start + Duration::from_millis(100)), None);
        assert_eq!(drag.tick(start + Duration::from_millis(300)), None);
        assert_eq!(drag.moved(start + Duration::from_millis(320)), None);
        assert_eq!(drag.tick(start + Duration::from_millis(570)), Some(false));
        assert_eq!(drag.tick(start + Duration::from_millis(900)), None);
        assert_eq!(drag.moved(start + Duration::from_millis(950)), Some(true));
    }

    fn rect(x: f64, y: f64) -> Rect {
        Rect {
            x,
            y,
            width: 800.0,
            height: 600.0,
        }
    }

    #[test]
    fn a_frame_turns_over_into_appkit_s_coordinates() {
        let rect = appkit_frame(
            Rect {
                x: 100.0,
                y: 50.0,
                width: 400.0,
                height: 300.0,
            },
            1000.0,
        );
        assert_eq!((rect.origin.x, rect.origin.y), (100.0, 650.0));
        assert_eq!((rect.size.width, rect.size.height), (400.0, 300.0));
    }

    #[test]
    fn only_a_press_on_the_title_bar_can_drag_the_window() {
        let window = rect(100.0, 50.0);
        assert!(Grab::new(window, (400.0, 64.0)).is_some());
        // The top edge resizes, the content and the outside do neither.
        assert!(Grab::new(window, (400.0, 52.0)).is_none());
        assert!(Grab::new(window, (400.0, 300.0)).is_none());
        assert!(Grab::new(window, (50.0, 64.0)).is_none());
    }

    #[test]
    fn a_title_bar_drag_is_followed_from_the_mouse_once_the_app_confirms_it() {
        let start = Instant::now();
        let mut grab = Grab::new(rect(100.0, 50.0), (400.0, 64.0)).unwrap();
        assert!(grab.due(start));
        // Not moved yet: nothing to follow.
        assert!(!grab.confirm(rect(100.0, 50.0), (402.0, 64.0), start));
        // The app's frame lags the mouse a little, but moves with it.
        assert!(grab.confirm(rect(130.0, 60.0), (450.0, 80.0), start));
        assert_eq!(grab.predict((500.0, 100.0)), rect(200.0, 86.0));
        assert!(!grab.due(start + Duration::from_millis(50)));
        assert!(grab.due(start + Duration::from_millis(100)));
        // A frame far from the mouse stops the following.
        assert!(!grab.confirm(rect(900.0, 60.0), (450.0, 80.0), start));
        // So does a change of size: that is a resize.
        assert!(grab.confirm(rect(130.0, 60.0), (450.0, 80.0), start));
        let resized = Rect {
            width: 820.0,
            ..rect(130.0, 60.0)
        };
        assert!(!grab.confirm(resized, (450.0, 80.0), start));
    }

    #[test]
    fn only_an_app_s_own_windows_are_marked() {
        assert!(markable(Some("AXWindow"), Some("AXStandardWindow")));
        assert!(markable(None, None));
        for subrole in [
            "AXDialog",
            "AXSystemDialog",
            "AXFloatingWindow",
            "AXSystemFloatingWindow",
            "AXUnknown",
        ] {
            assert!(!markable(Some("AXWindow"), Some(subrole)), "{subrole}");
        }
        assert!(!markable(Some("AXSheet"), None));
    }

    #[test]
    fn the_dock_s_notifications_open_and_close_the_overview() {
        let mut events = Events::default();
        events.hear("AXExposeShowAllWindows");
        assert_eq!(events.overview, Some(true));
        assert!(!events.changed);
        events.hear("AXExposeExit");
        assert_eq!(events.overview, Some(false));
        events.hear("AXWindowMoved");
        assert!(events.changed && events.moved);
        let mut focus = Events::default();
        focus.hear("AXFocusedWindowChanged");
        assert!(focus.changed && !focus.moved && focus.overview.is_none());
    }

    #[test]
    fn an_empty_window_has_no_frame() {
        let origin = CGPoint::new(10.0, 20.0);
        assert_eq!(
            window_rect(origin, CGSize::new(300.0, 200.0)),
            Some(Rect {
                x: 10.0,
                y: 20.0,
                width: 300.0,
                height: 200.0
            })
        );
        assert_eq!(window_rect(origin, CGSize::new(0.0, 200.0)), None);
    }

    #[test]
    fn start_and_stop_are_idempotent() {
        stop();
        stop();
        assert_eq!(RUNNING.load(Ordering::SeqCst), 0);
    }
}
