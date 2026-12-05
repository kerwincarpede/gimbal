use std::{
    cell::RefCell,
    ffi::c_void,
    ptr,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use core_foundation::{
    base::{CFType, CFTypeID, CFTypeRef, TCFType},
    boolean::CFBoolean,
    string::{CFString, CFStringRef},
};
use core_graphics::geometry::{CGPoint, CGSize};
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSScreen, NSWindow, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use tauri::{AppHandle, Runtime, WebviewWindow};

use super::{Focused, Rect, skylight};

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

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: CFStringRef;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
    fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

const POSITION: u32 = 1;
const SIZE: u32 = 2;
const SLICE: f64 = 0.03;
const DOCK_CHECK: Duration = Duration::from_secs(2);
const DRAG_QUIET: Duration = Duration::from_millis(150);
const TIMEOUT: f32 = 0.25;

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

const DOCK_NOTIFICATIONS: [&str; 4] = [
    "AXExposeShowAllWindows",
    "AXExposeShowFrontWindows",
    "AXExposeShowDesktop",
    "AXExposeExit",
];

static NATIVE_MOVE: AtomicU64 = AtomicU64::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();

fn millis() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

static RUNNING: AtomicU64 = AtomicU64::new(0);
static NEXT: Mutex<u64> = Mutex::new(0);

#[derive(Debug, Default, PartialEq)]
struct Events {
    changed: bool,
    moved: bool,
    overview: Option<bool>,
}

impl Events {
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
    static EVENTS: RefCell<Events> = RefCell::new(Events::default());
}

pub(super) fn supported() -> bool {
    true
}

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

pub(super) fn stop() {
    let _next = NEXT.lock().unwrap_or_else(|e| e.into_inner());
    RUNNING.store(0, Ordering::SeqCst);
}

#[derive(Debug, Default)]
struct Drag {
    last_move: Option<Instant>,
}

impl Drag {
    fn moved(&mut self, now: Instant) -> Option<bool> {
        let started = self.last_move.is_none();
        self.last_move = Some(now);
        started.then_some(true)
    }

    fn tick(&mut self, now: Instant) -> Option<bool> {
        let last = self.last_move?;
        (now.duration_since(last) >= DRAG_QUIET).then(|| {
            self.last_move = None;
            false
        })
    }
}

struct Observer {
    pid: i32,
    observer: CFType,
    source: CFTypeRef,
    run_loop: CFTypeRef,
}

impl Observer {
    fn new(pid: i32, notifications: &[&str]) -> Option<Self> {
        let mut observer: CFTypeRef = ptr::null();
        let created = unsafe { AXObserverCreate(pid, on_notification, &raw mut observer) };
        if created != 0 || observer.is_null() {
            return None;
        }
        let observer = unsafe { CFType::wrap_under_create_rule(observer) };
        let element = app_element(pid)?;
        for name in notifications {
            let name = CFString::new(name);
            unsafe {
                AXObserverAddNotification(
                    observer.as_CFTypeRef(),
                    element.as_CFTypeRef(),
                    name.as_concrete_TypeRef(),
                    ptr::null_mut(),
                );
            }
        }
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

    fn watch_window(&self, window: &CFType) {
        let name = CFString::new("AXUIElementDestroyed");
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
    let name = unsafe { CFString::wrap_under_get_rule(notification) }.to_string();
    let _ = EVENTS.try_with(|events| events.borrow_mut().hear(&name));
}

fn track<R: Runtime>(app: &AppHandle<R>, generation: u64) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || follow_window_server(handle));
    let mut observer: Option<Observer> = None;
    let mut dock: Option<Observer> = None;
    let mut dock_checked: Option<Instant> = None;
    let mut overview = false;
    let mut drag = Drag::default();
    let mut last: Option<Option<Focused>> = None;
    let mut native_seen = NATIVE_MOVE.load(Ordering::SeqCst);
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
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode as *const c_void, SLICE, 0) };
        let mut events = EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()));
        if let Some(open) = events.overview
            && open != overview
        {
            overview = open;
            super::report_overview(app, open);
            changed |= !open;
        }
        let native = NATIVE_MOVE.load(Ordering::SeqCst);
        if native != native_seen {
            native_seen = native;
            events.moved = true;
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
        let layout = super::layout_refresh();
        if !(changed || events.changed || layout.is_some()) {
            continue;
        }
        let focused = if layout.is_some() {
            frontmost_pid().and_then(|pid| {
                focused_window(
                    pid,
                    observer.as_ref().filter(|observer| observer.pid == pid),
                )
            })
        } else {
            pid.and_then(|pid| focused_window(pid, observer.as_ref()))
        };
        if let Some(generation) = layout
            && !super::resume_layout(app, generation, focused.clone())
        {
            continue;
        }
        if last.as_ref() != Some(&focused) {
            let window = focused.as_ref().map_or(0, |f| f.window);
            if last
                .as_ref()
                .and_then(Option::as_ref)
                .map_or(0, |f| f.window)
                != window
            {
                let _ = app.run_on_main_thread(move || {
                    super::native_window(skylight::watch(window as u32).then_some(window));
                });
            }
            if layout.is_none() {
                super::report(app, focused.clone());
            }
            last = Some(focused);
        }
    }
    if drag.last_move.is_some() {
        super::report_drag(app, false);
    }
    if overview {
        super::report_overview(app, false);
    }
}

fn follow_window_server<R: Runtime>(app: AppHandle<R>) {
    skylight::start(move |window, rect| {
        NATIVE_MOVE.store(millis(), Ordering::SeqCst);
        super::moved_natively(&app, u64::from(window), rect);
    });
}

pub(super) fn on_main_thread() -> bool {
    MainThreadMarker::new().is_some()
}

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
    let ns: &NSWindow = unsafe { &*pointer.cast::<NSWindow>() };
    let Some(frame) = frame else {
        ns.orderOut(None);
        return;
    };
    let Some(primary) = NSScreen::screens(mtm).firstObject() else {
        return;
    };
    let rect = appkit_frame(frame, primary.frame().size.height);
    ns.setFrame_display_animate(rect, true, glide);
    if !ns.isVisible() {
        ns.orderFrontRegardless();
    }
}

fn appkit_frame(frame: Rect, primary_height: f64) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, primary_height - frame.y - frame.height),
        NSSize::new(frame.width, frame.height),
    )
}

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
    let element = unsafe { AXUIElementCreateApplication(pid) };
    if element.is_null() {
        return None;
    }
    let element = unsafe { CFType::wrap_under_create_rule(element) };
    unsafe { AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), TIMEOUT) };
    Some(element)
}

fn attribute(element: &CFType, name: &str) -> Option<CFType> {
    let name = CFString::new(name);
    let mut value = ptr::null();
    let result = unsafe {
        AXUIElementCopyAttributeValue(
            element.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            &raw mut value,
        )
    };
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
    let read = unsafe {
        value.type_of() == AXValueGetTypeID()
            && AXValueGetValue(value.as_CFTypeRef(), kind, (&raw mut data).cast())
    };
    read.then_some(data)
}

fn window_number(element: &CFType) -> Option<u32> {
    static GET: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let found = *GET.get_or_init(|| unsafe {
        libc::dlsym(libc::RTLD_DEFAULT, c"_AXUIElementGetWindow".as_ptr()) as usize
    });
    if found == 0 {
        return None;
    }
    let get: AxGetWindow = unsafe { std::mem::transmute::<usize, AxGetWindow>(found) };
    let mut number = 0u32;
    (unsafe { get(element.as_CFTypeRef(), &raw mut number) } == 0 && number != 0).then_some(number)
}

fn text(element: &CFType, name: &str) -> Option<String> {
    attribute(element, name)
        .and_then(|value| value.downcast::<CFString>())
        .map(|value| value.to_string())
}

fn markable(role: Option<&str>, subrole: Option<&str>) -> bool {
    role.is_none_or(|role| role == "AXWindow")
        && subrole.is_none_or(|subrole| subrole == "AXStandardWindow")
}

fn frame(window: &CFType) -> Option<Rect> {
    let origin: CGPoint = geometry(window, "AXPosition", POSITION)?;
    let size: CGSize = geometry(window, "AXSize", SIZE)?;
    window_rect(origin, size)
}

fn focused_window(pid: i32, observer: Option<&Observer>) -> Option<Focused> {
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
    Some(Focused {
        rect,
        app: bundle_id(pid),
        title: text(&window, "AXTitle").unwrap_or_default(),
        full_screen: flag(&window, "AXFullScreen"),
        pid: pid as u32,
        window: window_number(&window).map_or(0, u64::from),
    })
}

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
        assert_eq!(drag.tick(start + Duration::from_millis(200)), None);
        assert_eq!(drag.moved(start + Duration::from_millis(220)), None);
        assert_eq!(drag.tick(start + Duration::from_millis(370)), Some(false));
        assert_eq!(drag.tick(start + Duration::from_millis(900)), None);
        assert_eq!(drag.moved(start + Duration::from_millis(950)), Some(true));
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
