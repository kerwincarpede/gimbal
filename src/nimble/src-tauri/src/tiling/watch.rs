//! Wakes the manager when any app's window moves or resizes, on macOS.
//!
//! One thread keeps an `AXObserver` on every regular app and runs its run
//! loop in short slices, listening for `AXWindowMoved` and
//! `AXWindowResized`. A burst of them is one gesture. Once the windows stop
//! changing for [`QUIET`], the manager is woken twice, [`SETTLE`] apart, so
//! its second look sees the window at rest and applies a hand resize or
//! drop at once instead of at the next tick.

use std::{
    cell::Cell,
    ffi::c_void,
    ptr,
    sync::Once,
    time::{Duration, Instant},
};

use core_foundation::{
    base::{CFType, CFTypeRef, TCFType},
    string::{CFString, CFStringRef},
};

type Callback = unsafe extern "C" fn(CFTypeRef, CFTypeRef, CFStringRef, *mut c_void);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXObserverCreate(pid: i32, callback: Callback, observer: *mut CFTypeRef) -> i32;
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

/// How long windows must stay unchanged before a gesture counts as over.
const QUIET: Duration = Duration::from_millis(120);
/// The gap between the two wakes, so the second sees a window at rest.
const SETTLE: Duration = Duration::from_millis(100);
/// How often the running apps are looked at again.
const REFRESH: Duration = Duration::from_secs(2);
/// One run-loop slice.
const SLICE: f64 = 0.04;

thread_local! {
    static HEARD: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "C" fn on_notification(
    _observer: CFTypeRef,
    _element: CFTypeRef,
    _notification: CFStringRef,
    _refcon: *mut c_void,
) {
    let _ = HEARD.try_with(|heard| heard.set(true));
}

/// An observer on one app, added to this thread's run loop.
struct Watch {
    pid: i32,
    _observer: CFType,
    source: CFTypeRef,
    run_loop: CFTypeRef,
}

impl Watch {
    fn new(pid: i32) -> Option<Self> {
        let mut observer: CFTypeRef = ptr::null();
        // SAFETY: The callback matches the signature and the out pointer is
        // local.
        let created = unsafe { AXObserverCreate(pid, on_notification, &raw mut observer) };
        if created != 0 || observer.is_null() {
            return None;
        }
        // SAFETY: A successful create returns an owned observer.
        let observer = unsafe { CFType::wrap_under_create_rule(observer) };
        // SAFETY: Creates an owned element for the process.
        let element = unsafe { AXUIElementCreateApplication(pid) };
        if element.is_null() {
            return None;
        }
        // SAFETY: A non-null create result is owned.
        let element = unsafe { CFType::wrap_under_create_rule(element) };
        for name in ["AXWindowMoved", "AXWindowResized"] {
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
        // SAFETY: The observer is live; its source lives as long as it does.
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

impl Drop for Watch {
    fn drop(&mut self) {
        if !self.source.is_null() {
            // SAFETY: The source was added to this run loop on this thread.
            unsafe { CFRunLoopRemoveSource(self.run_loop, self.source, kCFRunLoopDefaultMode) };
        }
    }
}

/// Starts watching, once. The thread lives as long as the app.
pub(crate) fn start() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("nimble-window-watch".into())
            .spawn(run);
    });
}

fn run() {
    let mut watches: Vec<Watch> = Vec::new();
    let mut refreshed: Option<Instant> = None;
    let mut last_heard: Option<Instant> = None;
    let mut second_wake: Option<Instant> = None;
    loop {
        if refreshed.is_none_or(|at| at.elapsed() >= REFRESH) {
            refreshed = Some(Instant::now());
            // SAFETY: Reads this process's Accessibility permission.
            if unsafe { AXIsProcessTrusted() } {
                let pids = super::macos::app_pids();
                watches.retain(|watch| pids.contains(&watch.pid));
                for pid in pids {
                    if !watches.iter().any(|watch| watch.pid == pid)
                        && let Some(watch) = Watch::new(pid)
                    {
                        watches.push(watch);
                    }
                }
            } else {
                watches.clear();
            }
        }
        // SAFETY: Runs this thread's own run loop for one short slice.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode as *const c_void, SLICE, 0) };
        if HEARD.with(|heard| heard.replace(false)) {
            last_heard = Some(Instant::now());
            second_wake = None;
        }
        if let Some(at) = last_heard
            && at.elapsed() >= QUIET
        {
            last_heard = None;
            crate::manager::window_settled();
            second_wake = Some(Instant::now() + SETTLE);
        }
        if let Some(at) = second_wake
            && Instant::now() >= at
        {
            second_wake = None;
            crate::manager::window_settled();
        }
    }
}
