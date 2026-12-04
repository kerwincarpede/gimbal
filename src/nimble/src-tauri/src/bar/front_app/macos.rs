//! The macOS side of the front app: who is in front, and their icon.

use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSImage, NSRunningApplication,
    NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};

use super::{FrontApp, cached_icon};

/// How large an app's icon is drawn, in points. The bar shows it at 16 to 20.
const ICON_POINTS: f64 = 32.0;

/// The app's icon as a small PNG.
#[allow(deprecated)] // `lockFocus` is the short way to draw into a new image.
fn icon_png(app: &NSRunningApplication) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let icon = app.icon()?;
        let size = NSSize::new(ICON_POINTS, ICON_POINTS);
        let small = NSImage::initWithSize(NSImage::alloc(), size);
        small.lockFocus();
        icon.drawInRect_fromRect_operation_fraction(
            NSRect::new(NSPoint::new(0.0, 0.0), size),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0)),
            NSCompositingOperation::Copy,
            1.0,
        );
        small.unlockFocus();
        let tiff = small.TIFFRepresentation()?;
        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
        // SAFETY: The empty dictionary needs no keys of any type.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        Some(png.to_vec())
    })
}

fn icon(app: &NSRunningApplication, bundle_id: &str) -> Option<String> {
    cached_icon(bundle_id, || icon_png(app))
}

/// Whether the app with this process ID is still running.
pub(in crate::bar) fn is_running(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|app| !app.isTerminated())
}

/// The app in front, with its icon.
pub(in crate::bar) fn current_front_app() -> Option<FrontApp> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let pid = app.processIdentifier();
        let bundle_id = app.bundleIdentifier().map(|id| id.to_string());
        let name = app
            .localizedName()
            .map(|name| name.to_string())
            .or_else(|| bundle_id.clone())?;
        Some(FrontApp {
            pid,
            icon: bundle_id.as_deref().and_then(|id| icon(&app, id)),
            name,
            bundle_id,
        })
    })
}
