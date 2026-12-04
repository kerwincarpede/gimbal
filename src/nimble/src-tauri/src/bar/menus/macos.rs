//! The macOS side of the bar's menus.

use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use core_graphics::display::CGDisplay;
use core_graphics::event::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use super::apple::{self, Plan};
use super::{AppleAction, MenusRequest, OPEN_SETTINGS_EVENT};
use crate::runtime::executor::{Launcher, SystemLauncher};

/// How long the bar has to give the keyboard back before System Events presses a chord.
const KEYBOARD_BACK: Duration = Duration::from_millis(120);

/// The model and macOS version in the Apple menu's header. Mirrors
/// `AppleHeader` in `src/bar/menus/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Header {
    model: String,
    version: String,
}

/// Runs a request for the bar with this label.
pub(super) fn handle(app: &AppHandle, label: &str, request: MenusRequest) -> Result<Value, String> {
    match request {
        MenusRequest::AppleHeader => {
            serde_json::to_value(header()).map_err(|error| error.to_string())
        }
        MenusRequest::Apple { action } => run(app, action).map(|()| Value::Null),
        MenusRequest::ShowMenuBar => {
            super::super::macos::reveal_menu_bar(app, label).map(|()| Value::Null)
        }
    }
}

/// Reads the hardware profile once, because it takes a moment.
fn header() -> &'static Header {
    static HEADER: OnceLock<Header> = OnceLock::new();
    HEADER.get_or_init(|| Header {
        model: output(
            "/usr/sbin/system_profiler",
            &["SPHardwareDataType", "-json"],
        )
        .and_then(|json| apple::parse_model(&json))
        .unwrap_or_else(|| "Mac".into()),
        version: output("/usr/bin/sw_vers", &["-productVersion"])
            .map(|version| version.trim().to_owned())
            .filter(|version| !version.is_empty())
            .unwrap_or_default(),
    })
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run(app: &AppHandle, action: AppleAction) -> Result<(), String> {
    match apple::plan(action) {
        Plan::Spawn { program, args } => {
            let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
            SystemLauncher.spawn_detached(program, &args)
        }
        Plan::SystemEvents { args } => system_events(args),
        Plan::NimbleSettings => {
            crate::background::reopen(app);
            app.emit_to(crate::background::MAIN, OPEN_SETTINGS_EVENT, ())
                .map_err(|error| error.to_string())
        }
        Plan::RecoverWindows => crate::manager::recover(),
    }
}

/// Has System Events press a chord, which is the one way macOS 27 runs Force
/// Quit and Lock Screen from another app. The first use asks the user to let
/// Nimble control System Events. Waits for the answer, so a refusal is reported.
fn system_events(args: &[&str]) -> Result<(), String> {
    std::thread::sleep(KEYBOARD_BACK);
    let output = Command::new("/usr/bin/osascript")
        .args(args)
        .output()
        .map_err(|error| format!("Could not run osascript: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(apple::system_events_failure(&String::from_utf8_lossy(
            &output.stderr,
        )))
    }
}

/// Moves the pointer to a point in AppKit's global coordinates, which count up
/// from the main display's bottom edge. Warping makes no event, so one is
/// posted to let the window server notice the pointer reached the edge.
pub(crate) fn warp_pointer(x: f64, y: f64) {
    let point = CGPoint::new(x, CGDisplay::main().bounds().size.height - y);
    let _ = CGDisplay::warp_mouse_cursor_position(point);
    if let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        && let Ok(event) =
            CGEvent::new_mouse_event(source, CGEventType::MouseMoved, point, CGMouseButton::Left)
    {
        event.post(CGEventTapLocation::HID);
    }
}
