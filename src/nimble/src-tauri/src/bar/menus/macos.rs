//! The macOS side of the bar's menus.

use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use core_graphics::display::CGDisplay;
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, KeyCode,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use super::apple::{self, Modifier, Plan};
use super::{AppleAction, MenusRequest, OPEN_SETTINGS_EVENT};
use crate::runtime::executor::{Launcher, SystemLauncher};
use crate::runtime::permissions::{self, PermissionState};

/// How long the bar has to give the keyboard back before a chord is pressed.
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
        Plan::Keys { modifiers, key } => press(modifiers, key),
        Plan::NimbleSettings => {
            crate::background::reopen(app);
            app.emit_to(crate::background::MAIN, OPEN_SETTINGS_EVENT, ())
                .map_err(|error| error.to_string())
        }
        Plan::RecoverWindows => crate::manager::recover(),
    }
}

/// Presses a chord the way a keyboard would. Posting key events needs the
/// Accessibility permission Nimble already asks for.
fn press(modifiers: &[Modifier], key: u16) -> Result<(), String> {
    if permissions::current().accessibility != PermissionState::Allowed {
        return Err("Allow Nimble in Accessibility settings to use this item.".into());
    }
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|()| "Could not press the keys.".to_owned())?;
    let post = |code: u16, down: bool, flags: CGEventFlags| -> Result<(), String> {
        let event = CGEvent::new_keyboard_event(source.clone(), code, down)
            .map_err(|()| "Could not press the keys.".to_owned())?;
        event.set_flags(flags);
        event.post(CGEventTapLocation::HID);
        Ok(())
    };
    std::thread::sleep(KEYBOARD_BACK);
    let mut held = Vec::new();
    let mut flags = CGEventFlags::empty();
    for modifier in modifiers {
        let (code, flag) = match modifier {
            Modifier::Command => (KeyCode::COMMAND, CGEventFlags::CGEventFlagCommand),
            Modifier::Option => (KeyCode::OPTION, CGEventFlags::CGEventFlagAlternate),
            Modifier::Control => (KeyCode::CONTROL, CGEventFlags::CGEventFlagControl),
        };
        flags |= flag;
        held.push((code, flags));
        post(code, true, flags)?;
    }
    post(key, true, flags)?;
    post(key, false, flags)?;
    for (index, (code, _)) in held.iter().enumerate().rev() {
        let remaining = index
            .checked_sub(1)
            .map_or(CGEventFlags::empty(), |before| held[before].1);
        post(*code, false, remaining)?;
    }
    Ok(())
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
