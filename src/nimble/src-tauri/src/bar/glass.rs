//! Native glass behind a bar's capsules, notch extension and open panel.
//!
//! CSS blur cannot see the desktop, so each bar reports the rectangles that
//! should be glass and Nimble places one native view behind the webview for
//! each: `NSGlassEffectView` on macOS 26 and later, `NSVisualEffectView`
//! before. Views that a report no longer lists are removed.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use serde::Deserialize;

/// One glass area in the bar's webview, in points from its top-left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GlassRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Bottom corner radius in points.
    #[serde(default)]
    pub radius: f64,
    /// Top corner radius in points. Tabs and the notch extension are square
    /// at the top edge of the display.
    #[serde(default)]
    pub top_radius: f64,
    /// How opaque the glass is, from 0 to 1, so it fades in and out with the
    /// capsule or panel it sits behind.
    #[serde(default = "opaque")]
    pub alpha: f64,
}

fn opaque() -> f64 {
    1.0
}

/// The most rectangles one bar may ask for: capsules, the sleeve and a panel.
const LIMIT: usize = 32;

/// Drops empty or invalid rectangles and caps how many a bar can ask for.
fn sanitised(rects: Vec<GlassRect>) -> Vec<GlassRect> {
    rects
        .into_iter()
        .filter(|rect| {
            [
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                rect.radius,
                rect.top_radius,
                rect.alpha,
            ]
            .iter()
            .all(|value| value.is_finite())
                && rect.width >= 1.0
                && rect.height >= 1.0
        })
        .map(|rect| {
            let limit = rect.width.min(rect.height) / 2.0;
            GlassRect {
                radius: rect.radius.clamp(0.0, limit),
                top_radius: rect.top_radius.clamp(0.0, limit),
                alpha: rect.alpha.clamp(0.0, 1.0),
                ..rect
            }
        })
        .take(LIMIT)
        .collect()
}

/// The view's AppKit origin: `y` counts from the bottom unless the parent is flipped.
fn origin(rect: &GlassRect, parent_height: f64, flipped: bool) -> (f64, f64) {
    let y = if flipped {
        rect.y
    } else {
        parent_height - rect.y - rect.height
    };
    (rect.x, y)
}

/// Places glass behind this bar's webview, replacing what it reported before.
#[tauri::command]
pub(crate) fn bar_glass_update(
    window: tauri::WebviewWindow,
    rects: Vec<GlassRect>,
) -> Result<(), String> {
    let rects = sanitised(rects);
    #[cfg(target_os = "macos")]
    return update(window, rects);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, rects);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn update(window: tauri::WebviewWindow, rects: Vec<GlassRect>) -> Result<(), String> {
    if !window.label().starts_with("bar-") {
        return Err("This window has no Workspace bar.".into());
    }
    let target = window.clone();
    window
        .run_on_main_thread(move || native::apply(&target, rects))
        .map_err(|error| error.to_string())
}

/// Forgets a closed bar's views.
pub(crate) fn forget(label: &str) {
    #[cfg(target_os = "macos")]
    native::forget(label);
    #[cfg(not(target_os = "macos"))]
    let _ = label;
}

#[cfg(target_os = "macos")]
mod native {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{GlassRect, origin};

    /// `NSWindowBelow`.
    const BELOW: isize = -1;
    /// `NSVisualEffectMaterialPopover`, which follows the light or dark appearance
    /// as the text does under Glass Auto.
    const MATERIAL: isize = 6;
    /// `NSVisualEffectBlendingModeBehindWindow`.
    const BEHIND_WINDOW: isize = 0;
    /// `NSVisualEffectStateActive`, so the glass stays live in a background app.
    const ACTIVE: isize = 1;
    /// `NSViewMinYMargin`: keeps a view's distance from the top of a
    /// non-flipped parent while the bar window grows and shrinks for panels.
    const PIN_TOP: usize = 8;
    /// `kCALayerMinXMinYCorner | kCALayerMaxXMinYCorner`, the bottom corners
    /// of a layer in a non-flipped view.
    const BOTTOM_CORNERS: usize = 1 | 2;
    /// All four corners.
    const ALL_CORNERS: usize = 1 | 2 | 4 | 8;

    struct Placed {
        rects: Vec<GlassRect>,
        height: f64,
        views: Vec<Retained<AnyObject>>,
        /// macOS 26's container, and the view inside it that holds the glass.
        /// Glass views in one container share a single render pass, instead
        /// of each sampling the desktop and drawing on its own.
        container: Option<(Retained<AnyObject>, Retained<AnyObject>)>,
    }

    /// `NSViewWidthSizable | NSViewHeightSizable`.
    const FILL: usize = 2 | 16;

    /// A glass container with a plain host view, when this macOS has one.
    /// Returns `None`, leaving the glass views loose, if any step is missing.
    fn make_container(bounds: NSRect) -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
        let class = AnyClass::get(c"NSGlassEffectContainerView")?;
        let view_class = AnyClass::get(c"NSView")?;
        // SAFETY: Both classes are NSView subclasses with a plain `new`; the
        // selectors are checked before they are sent.
        unsafe {
            let container: Retained<AnyObject> = msg_send![class, new];
            let host: Retained<AnyObject> = msg_send![view_class, new];
            let sets_content: Bool =
                msg_send![&*container, respondsToSelector: objc2::sel!(setContentView:)];
            if !sets_content.as_bool() {
                return None;
            }
            let _: () = msg_send![&*host, setFrame: bounds];
            let _: () = msg_send![&*host, setAutoresizingMask: FILL];
            let _: () = msg_send![&*container, setContentView: &*host];
            let sets_spacing: Bool =
                msg_send![&*container, respondsToSelector: objc2::sel!(setSpacing:)];
            if sets_spacing.as_bool() {
                // Capsules never merge into one another.
                let _: () = msg_send![&*container, setSpacing: 0.0f64];
            }
            let _: () = msg_send![&*container, setFrame: bounds];
            let _: () = msg_send![&*container, setAutoresizingMask: FILL];
            Some((container, host))
        }
    }

    thread_local! {
        static PLACED: RefCell<HashMap<String, Placed>> = RefCell::new(HashMap::new());
    }

    fn glass_class() -> Option<&'static AnyClass> {
        AnyClass::get(c"NSGlassEffectView").or_else(|| AnyClass::get(c"NSVisualEffectView"))
    }

    fn is_glass_effect(view: &AnyObject) -> bool {
        AnyClass::get(c"NSGlassEffectView")
            .is_some_and(|class| unsafe { msg_send![view, isKindOfClass: class] })
    }

    /// A new glass view, configured but not yet placed.
    fn make_view() -> Option<Retained<AnyObject>> {
        let class = glass_class()?;
        // SAFETY: Both classes are NSView subclasses with a plain `new`.
        let view: Option<Retained<AnyObject>> = unsafe { msg_send![class, new] };
        let view = view?;
        // SAFETY: These setters exist on NSVisualEffectView; NSGlassEffectView
        // needs none of them. Both take a layer for the corner mask.
        unsafe {
            if !is_glass_effect(&view) {
                let _: () = msg_send![&*view, setMaterial: MATERIAL];
                let _: () = msg_send![&*view, setBlendingMode: BEHIND_WINDOW];
                let _: () = msg_send![&*view, setState: ACTIVE];
            }
            let _: () = msg_send![&*view, setWantsLayer: Bool::YES];
        }
        Some(view)
    }

    fn place(view: &AnyObject, rect: &GlassRect, parent_height: f64, flipped: bool) {
        let (x, y) = origin(rect, parent_height, flipped);
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(rect.width, rect.height));
        let uniform = (rect.radius - rect.top_radius).abs() < 0.5;
        // SAFETY: `view` is a live NSView on the main thread; the layer, if
        // any, is its backing CALayer.
        unsafe {
            let _: () = msg_send![view, setFrame: frame];
            let _: () = msg_send![view, setAlphaValue: rect.alpha];
            if !flipped {
                let _: () = msg_send![view, setAutoresizingMask: PIN_TOP];
            }
            let glass = is_glass_effect(view);
            if glass {
                // A glass view draws its own shape; per-corner shapes go on its layer.
                let radius = if uniform { rect.radius } else { 0.0 };
                let _: () = msg_send![view, setCornerRadius: radius];
            }
            let layer: *mut AnyObject = msg_send![view, layer];
            if let Some(layer) = layer.as_ref() {
                let masked = !glass || !uniform;
                let corners = if uniform { ALL_CORNERS } else { BOTTOM_CORNERS };
                let radius = if masked { rect.radius } else { 0.0 };
                let _: () = msg_send![layer, setCornerRadius: radius];
                let _: () = msg_send![layer, setMaskedCorners: corners];
                let _: () = msg_send![layer, setMasksToBounds: Bool::new(masked)];
            }
        }
    }

    fn remove(views: &[Retained<AnyObject>]) {
        for view in views {
            // SAFETY: Removing a live NSView from its superview on the main thread.
            let _: () = unsafe { msg_send![&**view, removeFromSuperview] };
        }
    }

    pub(super) fn apply(window: &tauri::WebviewWindow, rects: Vec<GlassRect>) {
        let label = window.label().to_owned();
        let Ok(pointer) = window.ns_window() else {
            return;
        };
        // SAFETY: Tauri returns this webview's live NSWindow, used on the main thread.
        let Some(ns_window) = (unsafe { pointer.cast::<AnyObject>().as_ref() }) else {
            return;
        };
        // SAFETY: Every NSWindow has a content view.
        let content: *mut AnyObject = unsafe { msg_send![ns_window, contentView] };
        // SAFETY: A live content view or null.
        let Some(content) = (unsafe { content.as_ref() }) else {
            return;
        };
        PLACED.with_borrow_mut(|placed| {
            let entry = placed.entry(label).or_insert_with(|| Placed {
                rects: Vec::new(),
                height: 0.0,
                views: Vec::new(),
                container: None,
            });
            // SAFETY: Reading the content view's geometry on the main thread.
            let (bounds, flipped): (NSRect, bool) = unsafe {
                (msg_send![content, bounds], msg_send![content, isFlipped])
            };
            // The same rects in a resized window still need placing again.
            if entry.rects == rects && entry.height == bounds.size.height {
                return;
            }
            while entry.views.len() > rects.len() {
                if let Some(view) = entry.views.pop() {
                    remove(std::slice::from_ref(&view));
                }
            }
            if rects.is_empty() {
                // Nothing to draw: let the container go too.
                if let Some((container, _)) = entry.container.take() {
                    // SAFETY: Removing a live NSView from its superview on the main thread.
                    let _: () = unsafe { msg_send![&*container, removeFromSuperview] };
                }
            } else if entry.container.is_none()
                && AnyClass::get(c"NSGlassEffectView").is_some()
                && let Some((container, host)) = make_container(bounds)
            {
                // SAFETY: Adds the container behind every other subview, so it
                // sits under the transparent webview.
                let _: () = unsafe {
                    msg_send![content, addSubview: &*container, positioned: BELOW, relativeTo: std::ptr::null::<AnyObject>()]
                };
                entry.container = Some((container, host));
            }
            if let Some((container, host)) = &entry.container {
                // SAFETY: Both are live views on the main thread.
                unsafe {
                    let _: () = msg_send![&**container, setFrame: bounds];
                    let _: () = msg_send![&**host, setFrame: bounds];
                }
            }
            while entry.views.len() < rects.len() {
                let Some(view) = make_view() else {
                    break;
                };
                // SAFETY: Adds the view inside the glass container, or behind
                // every other subview, so it sits under the transparent webview.
                unsafe {
                    if let Some((_, host)) = &entry.container {
                        let _: () = msg_send![&**host, addSubview: &*view];
                    } else {
                        let _: () = msg_send![content, addSubview: &*view, positioned: BELOW, relativeTo: std::ptr::null::<AnyObject>()];
                    }
                }
                entry.views.push(view);
            }
            for (view, rect) in entry.views.iter().zip(&rects) {
                place(view, rect, bounds.size.height, flipped);
            }
            entry.rects = rects;
            entry.height = bounds.size.height;
        });
    }

    pub(super) fn forget(label: &str) {
        PLACED.with_borrow_mut(|placed| {
            if let Some(entry) = placed.remove(label) {
                remove(&entry.views);
                if let Some((container, _)) = entry.container {
                    // SAFETY: Removing a live NSView from its superview on the main thread.
                    let _: () = unsafe { msg_send![&*container, removeFromSuperview] };
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{GlassRect, LIMIT, origin, sanitised};

    fn rect(x: f64, y: f64, width: f64, height: f64, radius: f64) -> GlassRect {
        GlassRect {
            x,
            y,
            width,
            height,
            radius,
            top_radius: radius,
            alpha: 1.0,
        }
    }

    #[test]
    fn flips_to_appkit_coordinates_unless_the_parent_is_flipped() {
        let capsule = rect(8.0, 4.0, 120.0, 32.0, 10.0);
        assert_eq!(origin(&capsule, 36.0, false), (8.0, 0.0));
        assert_eq!(origin(&capsule, 36.0, true), (8.0, 4.0));
    }

    #[test]
    fn drops_empty_and_invalid_rects_and_caps_the_radius() {
        let kept = sanitised(vec![
            rect(0.0, 0.0, 0.5, 32.0, 4.0),
            rect(f64::NAN, 0.0, 40.0, 32.0, 4.0),
            rect(0.0, 0.0, 40.0, 32.0, 40.0),
        ]);
        assert_eq!(kept, [rect(0.0, 0.0, 40.0, 32.0, 16.0)]);
        let faded = GlassRect {
            alpha: 1.5,
            ..rect(0.0, 0.0, 40.0, 32.0, 4.0)
        };
        assert_eq!(sanitised(vec![faded])[0].alpha, 1.0);
        let many = sanitised(vec![rect(0.0, 0.0, 10.0, 10.0, 0.0); LIMIT + 5]);
        assert_eq!(many.len(), LIMIT);
    }

    #[test]
    fn reads_the_rects_a_bar_sends() {
        let parsed: Vec<GlassRect> = serde_json::from_value(serde_json::json!([
            {"x": 1, "y": 2, "width": 3, "height": 4}
        ]))
        .unwrap();
        assert_eq!(parsed[0].radius, 0.0);
        assert_eq!(parsed[0].alpha, 1.0);
        let tab: Vec<GlassRect> = serde_json::from_value(serde_json::json!([
            {"x": 0, "y": 0, "width": 80, "height": 36, "radius": 12, "topRadius": 0}
        ]))
        .unwrap();
        assert_eq!((tab[0].radius, tab[0].top_radius), (12.0, 0.0));
    }
}
