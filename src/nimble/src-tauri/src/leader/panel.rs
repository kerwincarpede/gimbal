use tauri::{Runtime, WebviewWindow};

#[cfg(target_os = "macos")]
static PANEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn is_panel() -> bool {
    #[cfg(target_os = "macos")]
    {
        PANEL.load(std::sync::atomic::Ordering::SeqCst)
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

pub fn reveal<R: Runtime>(overlay: &WebviewWindow<R>, revealed: bool) {
    #[cfg(target_os = "macos")]
    if is_panel() {
        let window = overlay.clone();
        let _ = overlay.run_on_main_thread(move || {
            if let Ok(window) = window.ns_window()
                && !window.is_null()
            {
                let alpha: f64 = if revealed { 1.0 } else { 0.0 };
                let _: () = unsafe {
                    objc2::msg_send![window.cast::<objc2::runtime::AnyObject>(), setAlphaValue: alpha]
                };
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (overlay, revealed);
}

#[cfg(target_os = "macos")]
pub fn convert<R: Runtime>(overlay: &WebviewWindow<R>) {
    if let Ok(window) = overlay.ns_window()
        && !window.is_null()
    {
        let converted = unsafe { macos::convert(window.cast()) };
        PANEL.store(converted, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn convert<R: Runtime>(_overlay: &WebviewWindow<R>) {}

#[cfg(target_os = "macos")]
pub(crate) use macos::swappable;

#[cfg(target_os = "macos")]
pub fn convert_click_through<R: Runtime>(overlay: &WebviewWindow<R>) -> bool {
    match overlay.ns_window() {
        Ok(window) if !window.is_null() => unsafe { macos::convert_click_through(window.cast()) },
        _ => false,
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2::{ClassType, MainThreadOnly, define_class};
    use objc2_app_kit::{
        NSPanel, NSResponder, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
    };
    use objc2_foundation::NSRect;

    define_class!(
        #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "NimbleLeaderPanel"]
        struct LeaderPanel;

        impl LeaderPanel {
            #[unsafe(method(canBecomeKeyWindow))]
            fn can_become_key_window(&self) -> bool {
                true
            }

            #[unsafe(method(canBecomeMainWindow))]
            fn can_become_main_window(&self) -> bool {
                false
            }
        }
    );

    define_class!(
        #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "NimbleHighlightPanel"]
        struct HighlightPanel;

        impl HighlightPanel {
            #[unsafe(method(canBecomeKeyWindow))]
            fn can_become_key_window(&self) -> bool {
                false
            }

            #[unsafe(method(canBecomeMainWindow))]
            fn can_become_main_window(&self) -> bool {
                false
            }

            #[unsafe(method(constrainFrameRect:toScreen:))]
            fn constrain_frame_rect(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
                frame
            }
        }
    );

    pub(super) fn click_through_behavior(
        current: NSWindowCollectionBehavior,
    ) -> NSWindowCollectionBehavior {
        (current
            - NSWindowCollectionBehavior::MoveToActiveSpace
            - NSWindowCollectionBehavior::Managed
            - NSWindowCollectionBehavior::Stationary)
            | NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Transient
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle
    }

    pub(super) unsafe fn convert_click_through(window: *mut NSWindow) -> bool {
        let window = unsafe { &*window };
        let object: &AnyObject = window.as_ref();
        if !swappable(object.class(), HighlightPanel::class(), NSWindow::class()) {
            return false;
        }
        let object: *const AnyObject = object;
        unsafe { objc2::ffi::object_setClass(object.cast_mut(), HighlightPanel::class()) };
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        window.setCollectionBehavior(click_through_behavior(window.collectionBehavior()));
        window.setHidesOnDeactivate(false);
        window.setIgnoresMouseEvents(true);
        true
    }

    pub(crate) fn swappable(current: &AnyClass, panel: &AnyClass, window: &AnyClass) -> bool {
        panel.instance_size() == window.instance_size()
            && current.instance_size() >= window.instance_size()
            && is_subclass(current, window)
    }

    fn is_subclass(class: &AnyClass, ancestor: &AnyClass) -> bool {
        let mut next = Some(class);
        while let Some(class) = next {
            if class == ancestor {
                return true;
            }
            next = class.superclass();
        }
        false
    }

    pub(super) unsafe fn convert(window: *mut NSWindow) -> bool {
        let window = unsafe { &*window };
        let object: &AnyObject = window.as_ref();
        if !swappable(object.class(), LeaderPanel::class(), NSWindow::class()) {
            return false;
        }
        let object: *const AnyObject = object;
        unsafe { objc2::ffi::object_setClass(object.cast_mut(), LeaderPanel::class()) };
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        let mut behavior =
            window.collectionBehavior() | NSWindowCollectionBehavior::FullScreenAuxiliary;
        if !behavior.contains(NSWindowCollectionBehavior::CanJoinAllSpaces) {
            behavior |= NSWindowCollectionBehavior::MoveToActiveSpace;
        }
        window.setCollectionBehavior(behavior);
        window.setHidesOnDeactivate(false);
        true
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use objc2::ClassType;
    use objc2::runtime::NSObject;
    use objc2_app_kit::{NSPanel, NSWindow};

    use super::macos::{click_through_behavior, swappable};
    use objc2_app_kit::NSWindowCollectionBehavior;

    #[test]
    fn a_highlight_overlay_joins_every_space_hides_in_mission_control_and_leaves_window_management()
    {
        let behavior = click_through_behavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::Managed
                | NSWindowCollectionBehavior::Stationary,
        );
        assert!(behavior.contains(NSWindowCollectionBehavior::CanJoinAllSpaces));
        assert!(behavior.contains(NSWindowCollectionBehavior::Transient));
        assert!(!behavior.contains(NSWindowCollectionBehavior::Stationary));
        assert!(behavior.contains(NSWindowCollectionBehavior::FullScreenAuxiliary));
        assert!(behavior.contains(NSWindowCollectionBehavior::IgnoresCycle));
        assert!(!behavior.contains(NSWindowCollectionBehavior::MoveToActiveSpace));
        assert!(!behavior.contains(NSWindowCollectionBehavior::Managed));
    }

    #[test]
    fn a_window_can_become_a_panel_but_not_another_object() {
        assert!(swappable(
            NSWindow::class(),
            NSPanel::class(),
            NSWindow::class()
        ));
        assert!(!swappable(
            NSObject::class(),
            NSPanel::class(),
            NSWindow::class()
        ));
    }
}
