#[derive(Debug, Default)]
struct Front {
    pid: Option<i32>,
    watching: bool,
}

impl Front {
    fn sample(&mut self, pid: Option<i32>, notified: bool) -> bool {
        let activated = self.watching && pid != self.pid;
        self.pid = pid;
        self.watching = true;
        activated || notified
    }

    fn pause(&mut self) {
        self.watching = false;
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::super::Event;
    use super::Front;
    use core_foundation::{
        base::{CFType, CFTypeRef, TCFType},
        string::{CFString, CFStringRef},
    };
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use std::sync::mpsc::Sender;
    use std::{cell::Cell, ffi::c_void, ptr, time::Duration};

    type AxObserverCallback = unsafe extern "C" fn(CFTypeRef, CFTypeRef, CFStringRef, *mut c_void);

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
        fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
        fn AXObserverCreate(
            pid: i32,
            callback: AxObserverCallback,
            observer: *mut CFTypeRef,
        ) -> i32;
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

    const SLICE: f64 = 0.03;
    const IDLE: Duration = Duration::from_millis(250);
    const NOTIFICATIONS: [&str; 2] = ["AXFocusedWindowChanged", "AXMainWindowChanged"];

    thread_local! {
        static NOTIFIED: Cell<bool> = const { Cell::new(false) };
    }

    struct Observer {
        pid: i32,
        _observer: CFType,
        source: CFTypeRef,
        run_loop: CFTypeRef,
    }

    impl Observer {
        fn new(pid: i32) -> Option<Self> {
            let mut observer: CFTypeRef = ptr::null();
            let created = unsafe { AXObserverCreate(pid, on_notification, &raw mut observer) };
            if created != 0 || observer.is_null() {
                return None;
            }
            let observer = unsafe { CFType::wrap_under_create_rule(observer) };
            let element = unsafe { AXUIElementCreateApplication(pid) };
            if element.is_null() {
                return None;
            }
            let element = unsafe { CFType::wrap_under_create_rule(element) };
            for name in NOTIFICATIONS {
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
                _observer: observer,
                source,
                run_loop,
            })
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
        _notification: CFStringRef,
        _refcon: *mut c_void,
    ) {
        let _ = NOTIFIED.try_with(|notified| notified.set(true));
    }

    fn frontmost_pid() -> Option<i32> {
        autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map(|app| app.processIdentifier())
        })
    }

    pub(in crate::manager) fn watch(
        events: Sender<Event>,
        wanted: impl Fn() -> bool + Send + 'static,
    ) {
        let _ = std::thread::Builder::new()
            .name("nimble-focus".into())
            .spawn(move || {
                let mut front = Front::default();
                let mut observer: Option<Observer> = None;
                loop {
                    if !wanted() {
                        observer = None;
                        front.pause();
                        std::thread::sleep(IDLE);
                        continue;
                    }
                    let pid = frontmost_pid();
                    if observer.as_ref().map(|o| o.pid) != pid {
                        let trusted = unsafe { AXIsProcessTrusted() };
                        observer = pid.filter(|_| trusted).and_then(Observer::new);
                    }
                    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode as *const c_void, SLICE, 0) };
                    let notified = NOTIFIED.with(|notified| notified.replace(false));
                    if front.sample(pid, notified) && events.send(Event::Wake).is_err() {
                        return;
                    }
                }
            });
    }
}

#[cfg(target_os = "macos")]
pub(super) use native::watch;

#[cfg(test)]
mod tests {
    use super::Front;

    #[test]
    fn wakes_on_app_activation_and_focus_notifications_only() {
        let mut front = Front::default();
        assert!(!front.sample(Some(1), false));
        assert!(!front.sample(Some(1), false));
        assert!(front.sample(Some(1), true));
        assert!(front.sample(Some(2), false));
        assert!(front.sample(None, false));
        assert!(!front.sample(None, false));
    }

    #[test]
    fn a_pause_forgets_activations_while_nothing_watched() {
        let mut front = Front::default();
        front.sample(Some(1), false);
        front.pause();
        assert!(!front.sample(Some(2), false));
        assert!(front.sample(Some(3), false));
    }
}
