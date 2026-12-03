//! On macOS the leader menu is a non-activating panel, like Spotlight: it
//! takes the keyboard without making Nimble the active app. Focus never
//! leaves the app the user was in, so nothing has to hand it back when the
//! menu closes, and a window manager that follows focus (such as AeroSpace)
//! has no Nimble window to pull it to another workspace after an action.
//!
//! Other systems keep the ordinary window, and [`is_panel`] is false there.

use tauri::{Runtime, WebviewWindow};

#[cfg(target_os = "macos")]
static PANEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the overlay became a panel, so showing it needs no activation
/// and closing it needs no focus handed back.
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

/// Shows or hides the panel's contents while it stays open with the
/// keyboard, so a menu can take keys before it is seen. Only a panel is
/// ever hidden: an ordinary window shows as soon as it opens.
pub fn reveal<R: Runtime>(overlay: &WebviewWindow<R>, revealed: bool) {
    #[cfg(target_os = "macos")]
    if is_panel() {
        let window = overlay.clone();
        let _ = overlay.run_on_main_thread(move || {
            if let Ok(window) = window.ns_window()
                && !window.is_null()
            {
                let alpha: f64 = if revealed { 1.0 } else { 0.0 };
                // SAFETY: The live NSWindow of the overlay, on the main thread.
                let _: () = unsafe {
                    objc2::msg_send![window.cast::<objc2::runtime::AnyObject>(), setAlphaValue: alpha]
                };
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (overlay, revealed);
}

/// Turns the overlay into a non-activating panel. Must run on the main
/// thread, once, before the overlay is first shown. If AppKit's classes are
/// not laid out as expected the window is left as it is and the menu keeps
/// activating Nimble as before.
#[cfg(target_os = "macos")]
pub fn convert<R: Runtime>(overlay: &WebviewWindow<R>) {
    if let Ok(window) = overlay.ns_window()
        && !window.is_null()
    {
        // SAFETY: Tauri returns the live NSWindow of this webview window,
        // and the caller is on the main thread.
        let converted = unsafe { macos::convert(window.cast()) };
        PANEL.store(converted, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn convert<R: Runtime>(_overlay: &WebviewWindow<R>) {}

/// Whether the native window can take a fieldless panel subclass safely.
#[cfg(target_os = "macos")]
pub(crate) use macos::swappable;

/// Turns a focus highlight overlay into a panel that never takes focus or
/// clicks, sits on every Space and over full-screen apps, and that a window
/// manager such as AeroSpace leaves alone, as it does the leader menu.
/// Must run on the main thread before the overlay is shown; returns whether
/// it became one.
#[cfg(target_os = "macos")]
pub fn convert_click_through<R: Runtime>(overlay: &WebviewWindow<R>) -> bool {
    match overlay.ns_window() {
        // SAFETY: Tauri returns the live NSWindow of this webview window,
        // and the caller is on the main thread.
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
        /// A panel that can take the keyboard although it has no title bar,
        /// and that never becomes the app's main window.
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
        /// A panel that never takes the keyboard or becomes main: the focus
        /// highlight's overlay, which only draws.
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

            /// Keeps the frame it is given. AppKit would push the overlay
            /// below the menu bar, which drew every mark that much too low.
            #[unsafe(method(constrainFrameRect:toScreen:))]
            fn constrain_frame_rect(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
                frame
            }
        }
    );

    /// How a highlight overlay joins Spaces: on every one, over full-screen
    /// apps, out of window cycling, and hidden by Mission Control, where the
    /// windows it marks have moved. Moving to the active Space cannot go
    /// with joining every one.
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

    /// Gives `window` the highlight panel class, the non-activating style,
    /// and lets clicks through.
    ///
    /// # Safety
    ///
    /// `window` must point to a live NSWindow, on the main thread.
    pub(super) unsafe fn convert_click_through(window: *mut NSWindow) -> bool {
        // SAFETY: The caller promises a live NSWindow.
        let window = unsafe { &*window };
        let object: &AnyObject = window.as_ref();
        if !swappable(object.class(), HighlightPanel::class(), NSWindow::class()) {
            return false;
        }
        // SAFETY: As for the leader panel in `convert`.
        let object: *const AnyObject = object;
        unsafe { objc2::ffi::object_setClass(object.cast_mut(), HighlightPanel::class()) };
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        window.setCollectionBehavior(click_through_behavior(window.collectionBehavior()));
        window.setHidesOnDeactivate(false);
        window.setIgnoresMouseEvents(true);
        true
    }

    /// Whether an object of class `current` can take `panel` as its class:
    /// the panel adds no fields to NSWindow, and the object is a window at
    /// least that large, so every field stays where its code expects it.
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

    /// Gives `window` the panel class and the non-activating style.
    ///
    /// # Safety
    ///
    /// `window` must point to a live NSWindow, on the main thread.
    pub(super) unsafe fn convert(window: *mut NSWindow) -> bool {
        // SAFETY: The caller promises a live NSWindow.
        let window = unsafe { &*window };
        let object: &AnyObject = window.as_ref();
        if !swappable(object.class(), LeaderPanel::class(), NSWindow::class()) {
            return false;
        }
        // SAFETY: `swappable` checked that the panel class has exactly
        // NSWindow's fields and that this object is a window at least that
        // large. Fields a subclass added past them (Tao's window state) stay
        // in place and are read by offset, as before. The runtime is called
        // directly: objc2's `set_class` asserts equal sizes, and Tao's
        // window is larger than the panel by exactly those fields.
        let object: *const AnyObject = object;
        unsafe { objc2::ffi::object_setClass(object.cast_mut(), LeaderPanel::class()) };
        // NSPanel applies the non-activating style when it is set on a panel,
        // so set it only now the window is one.
        window.setStyleMask(window.styleMask() | NSWindowStyleMask::NonactivatingPanel);
        // Shown over full-screen apps, and on the Space in use rather than
        // switching to the one it was last shown on. AppKit refuses moving
        // with the Space together with joining every Space.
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
        // AppKit's panel adds no fields to its window, which the swap relies on.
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
