//! Wakes the manager loop as soon as focus moves on macOS, so desk
//! selection, hooks and `nimble subscribe` follow it at once instead of at
//! the next one-second tick.
//!
//! One thread keeps an `AXObserver` on the frontmost app, as the focus
//! highlight does, and runs its run loop in short slices. Between slices it
//! checks which app is frontmost. A new frontmost app, or a focused or main
//! window change in the current one, sends one [`Event::Wake`].

/// Decides when a focus sample should wake the manager.
#[derive(Debug, Default)]
struct Front {
    pid: Option<i32>,
    watching: bool,
}

impl Front {
    /// The frontmost app is `pid`; `notified` says whether its observer saw
    /// a focus change. Returns whether to wake the manager.
    fn sample(&mut self, pid: Option<i32>, notified: bool) -> bool {
        let activated = self.watching && pid != self.pid;
        self.pid = pid;
        self.watching = true;
        activated || notified
    }

    /// Watching paused; the next sample only records the frontmost app.
    fn pause(&mut self) {
        self.watching = false;
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::super::Event;
    use super::Front;
    use std::sync::mpsc::Sender;
    use core_foundation::{
        base::{CFType, CFTypeRef, TCFType},
        string::{CFString, CFStringRef},
    };
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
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
        // Typed as highlight::macos declares them, so the declarations
        // never clash.
        fn CFRunLoopGetCurrent() -> *mut c_void;
        fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
        fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFStringRef);
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
    }

    /// How long one run-loop slice lasts before the frontmost app is checked.
    const SLICE: f64 = 0.03;
    /// How long to wait between checks while nothing needs focus.
    const IDLE: Duration = Duration::from_millis(250);
    /// The notifications that mean the frontmost app's focus moved.
    const NOTIFICATIONS: [&str; 2] = ["AXFocusedWindowChanged", "AXMainWindowChanged"];

    thread_local! {
        /// Whether the observer callback fired since the last slice.
        static NOTIFIED: Cell<bool> = const { Cell::new(false) };
    }

    /// An observer on one app, added to this thread's run loop.
    struct Observer {
        pid: i32,
        _observer: CFType,
        source: CFTypeRef,
        run_loop: CFTypeRef,
    }

    impl Observer {
        fn new(pid: i32) -> Option<Self> {
            let mut observer: CFTypeRef = ptr::null();
            // SAFETY: The callback matches AxObserverCallback and the out
            // pointer is local.
            let created = unsafe { AXObserverCreate(pid, on_notification, &raw mut observer) };
            if created != 0 || observer.is_null() {
                return None;
            }
            // SAFETY: A successful create returns an owned observer.
            let observer = unsafe { CFType::wrap_under_create_rule(observer) };
            // SAFETY: Creates an owned AX element for the process.
            let element = unsafe { AXUIElementCreateApplication(pid) };
            if element.is_null() {
                return None;
            }
            // SAFETY: A non-null create result is owned.
            let element = unsafe { CFType::wrap_under_create_rule(element) };
            for name in NOTIFICATIONS {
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
            // SAFETY: The observer is live; the source follows the get rule
            // and lives as long as the observer.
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
                // SAFETY: The source was added to this run loop on this thread.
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

    /// Watches focus while `wanted` holds, until the manager loop is gone.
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
                        // SAFETY: Reads this process's Accessibility permission.
                        let trusted = unsafe { AXIsProcessTrusted() };
                        observer = pid.filter(|_| trusted).and_then(Observer::new);
                    }
                    // SAFETY: Runs this thread's own run loop for one short slice.
                    unsafe {
                        CFRunLoopRunInMode(kCFRunLoopDefaultMode as *const c_void, SLICE, 0)
                    };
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
        // The first sample only records the frontmost app.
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
