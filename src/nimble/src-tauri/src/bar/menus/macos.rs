//! The macOS side of the bar's menus.

use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSBitmapImageFileType, NSBitmapImageRep,
    NSCompositingOperation, NSImage, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
use serde_json::Value;

use super::MenusRequest;
use super::front_app::{self, AppWindow, Detail, FrontApp, OtherApp};
use crate::runtime::permissions::{self, PermissionState};

/// Runs a menu request.
pub(super) fn handle(request: MenusRequest) -> Result<Value, String> {
    match request {
        MenusRequest::FrontApp { pid, workspace } => {
            serde_json::to_value(front_app_detail(pid, workspace.as_deref()))
                .map_err(|error| error.to_string())
        }
        MenusRequest::MenuBar { pid } => {
            serde_json::to_value(super::ax_menu::titles(pid)).map_err(|error| error.to_string())
        }
        MenusRequest::MenuItems { pid, path } => {
            serde_json::to_value(super::ax_menu::items(pid, &path)?)
                .map_err(|error| error.to_string())
        }
        MenusRequest::PressMenuItem { pid, path, title } => {
            super::ax_menu::press(pid, &path, &title).map(|()| Value::Null)
        }
        MenusRequest::HideApp { pid } => {
            let app = running(pid)?;
            // `hide` can answer false while the app still hides, for example
            // when it is not the active app, so the app's own state decides.
            front_app::happens_soon(app.hide(), || app.isHidden(), pause)
                .then_some(Value::Null)
                .ok_or_else(|| "The app did not hide.".into())
        }
        MenusRequest::QuitApp { pid } => {
            if pid as u32 == std::process::id() {
                return Err("Quit Nimble from its own menu.".into());
            }
            let app = running(pid)?;
            front_app::happens_soon(app.terminate(), || app.isTerminated(), pause)
                .then_some(Value::Null)
                .ok_or_else(|| "The app did not quit.".into())
        }
        MenusRequest::ActivateApp { bundle_id } => activate(&bundle_id).map(|()| Value::Null),
        MenusRequest::FocusWindow {
            pid,
            window,
            workspace,
        } => focus_window(pid, window, workspace.as_deref()).map(|()| Value::Null),
    }
}

fn pause() {
    std::thread::sleep(front_app::SETTLE_PAUSE);
}

/// Focuses a window. A minimised one is restored first, because raising a
/// window does not bring it back from the Dock.
fn focus_window(pid: i32, window: u64, workspace: Option<&str>) -> Result<(), String> {
    let reads = super::windows::read(pid);
    let located = crate::manager::locate_windows(
        pid,
        reads.iter().map(|read| read.element.clone()).collect(),
    );
    if let Some(read) = front_app::position_of(&located, window).map(|index| &reads[index])
        && read.minimized
    {
        super::windows::unminimize(&read.element)?;
    }
    crate::manager::focus_window(window, workspace)
}

/// How large an app's icon is drawn, in points. The bar shows it at 16 to 20.
const ICON_POINTS: f64 = 32.0;

fn running(pid: i32) -> Result<objc2::rc::Retained<NSRunningApplication>, String> {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .ok_or_else(|| "The app has closed.".into())
}

fn activate(bundle_id: &str) -> Result<(), String> {
    autoreleasepool(|_| {
        let app = NSRunningApplication::runningApplicationsWithBundleIdentifier(
            &NSString::from_str(bundle_id),
        )
        .firstObject()
        .ok_or("The app has closed.")?;
        #[allow(deprecated)]
        let asked =
            app.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
        asked
            .then_some(())
            .ok_or_else(|| "The app did not come forward.".into())
    })
}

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
    front_app::cached_icon(bundle_id, || icon_png(app))
}

/// Whether the app with this process ID is still running.
pub(crate) fn is_running(pid: i32) -> bool {
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|app| !app.isTerminated())
}

/// The app in front, with its icon.
pub(crate) fn current_front_app() -> Option<FrontApp> {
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

/// The front app's windows and the other apps in the Workspace. Reading other
/// apps' windows needs Accessibility; without it only the hint can be shown.
fn front_app_detail(pid: i32, workspace: Option<&str>) -> Detail {
    let accessible = permissions::current().accessibility == PermissionState::Allowed;
    let mut detail = Detail {
        accessible,
        ..Detail::default()
    };
    if !accessible {
        return detail;
    }
    let bundle_id = running(pid)
        .ok()
        .and_then(|app| app.bundleIdentifier())
        .map(|id| id.to_string());
    let reads = super::windows::read(pid);
    let located = crate::manager::locate_windows(
        pid,
        reads.iter().map(|read| read.element.clone()).collect(),
    );
    detail.windows = reads
        .into_iter()
        .zip(located)
        .filter_map(|(read, (id, workspace))| {
            Some(AppWindow {
                id: id?,
                title: read.title,
                workspace,
                minimized: read.minimized,
            })
        })
        .collect();
    if let Some(workspace) = workspace {
        detail.others = front_app::count_apps(
            crate::manager::workspace_windows(workspace),
            bundle_id.as_deref(),
        )
        .into_iter()
        .map(|(bundle_id, name, windows)| OtherApp {
            icon: autoreleasepool(|_| {
                NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
                    &bundle_id,
                ))
                .firstObject()
                .and_then(|app| icon(&app, &bundle_id))
            }),
            bundle_id,
            name,
            windows,
        })
        .collect();
    }
    detail
}
