//! What each Apple menu item does. Nimble cannot host the real Apple menu, so
//! each item runs the same action itself. Force Quit and Lock Screen ask System
//! Events to press their keys, which macOS asks the user to allow once.

use super::AppleAction;

/// How an item is carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    /// Starts a program and does not wait for what it opens.
    Spawn {
        program: &'static str,
        args: &'static [&'static str],
    },
    /// Asks System Events to press the key chord macOS binds to the action.
    /// Posting the keys from Nimble does nothing on recent macOS.
    SystemEvents { args: &'static [&'static str] },
    /// Opens Nimble's own Settings.
    NimbleSettings,
    /// Brings every window back to its visible frame.
    RecoverWindows,
}

const OPEN: &str = "/usr/bin/open";
const OSASCRIPT: &str = "/usr/bin/osascript";

/// System Events presses Option-Command-Escape, which opens Force Quit.
const FORCE_QUIT: &[&str] = &[
    "-e",
    "tell application \"System Events\" to key code 53 using {option down, command down}",
];
/// System Events presses Control-Command-Q, which locks the screen.
const LOCK_SCREEN: &[&str] = &[
    "-e",
    "tell application \"System Events\" to key code 12 using {control down, command down}",
];

/// The loginwindow events behind Restart, Shut Down and Log Out. They show
/// macOS's own confirmation, as the Apple menu does.
const RESTART: &[&str] = &["-e", "tell application \"loginwindow\" to «event aevtrrst»"];
const SHUT_DOWN: &[&str] = &["-e", "tell application \"loginwindow\" to «event aevtrsdn»"];
const LOG_OUT: &[&str] = &["-e", "tell application \"loginwindow\" to «event aevtlogo»"];

/// Plans one item.
pub(super) fn plan(action: AppleAction) -> Plan {
    match action {
        AppleAction::AboutThisMac => Plan::Spawn {
            program: OPEN,
            args: &["x-apple.systempreferences:com.apple.SystemProfiler.AboutExtension"],
        },
        AppleAction::SystemSettings => Plan::Spawn {
            program: OPEN,
            args: &["-b", "com.apple.systempreferences"],
        },
        AppleAction::AppStore => Plan::Spawn {
            program: OPEN,
            args: &["-b", "com.apple.AppStore"],
        },
        AppleAction::ForceQuit => Plan::SystemEvents { args: FORCE_QUIT },
        AppleAction::Sleep => Plan::Spawn {
            program: "/usr/bin/pmset",
            args: &["sleepnow"],
        },
        AppleAction::Restart => Plan::Spawn {
            program: OSASCRIPT,
            args: RESTART,
        },
        AppleAction::ShutDown => Plan::Spawn {
            program: OSASCRIPT,
            args: SHUT_DOWN,
        },
        AppleAction::LockScreen => Plan::SystemEvents { args: LOCK_SCREEN },
        AppleAction::LogOut => Plan::Spawn {
            program: OSASCRIPT,
            args: LOG_OUT,
        },
        AppleAction::NimbleSettings => Plan::NimbleSettings,
        AppleAction::RecoverWindows => Plan::RecoverWindows,
    }
}

/// What to tell the user when `osascript` could not make System Events press
/// a chord, from the error it printed.
pub(super) fn system_events_failure(stderr: &str) -> String {
    if stderr.contains("-1743") {
        "Allow Nimble to control System Events in Privacy & Security > Automation, then try again."
            .into()
    } else if stderr.contains("(1002)") || stderr.contains("not allowed to send keystrokes") {
        "Allow Nimble in Privacy & Security > Accessibility, then try again.".into()
    } else {
        let reason = stderr.trim();
        if reason.is_empty() {
            "System Events could not press the keys.".into()
        } else {
            format!("System Events could not press the keys: {reason}")
        }
    }
}

/// Reads the model name from `system_profiler SPHardwareDataType -json`.
pub(super) fn parse_model(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let name = value
        .get("SPHardwareDataType")?
        .get(0)?
        .get("machine_name")?
        .as_str()?
        .trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [AppleAction; 11] = [
        AppleAction::AboutThisMac,
        AppleAction::SystemSettings,
        AppleAction::AppStore,
        AppleAction::ForceQuit,
        AppleAction::Sleep,
        AppleAction::Restart,
        AppleAction::ShutDown,
        AppleAction::LockScreen,
        AppleAction::LogOut,
        AppleAction::NimbleSettings,
        AppleAction::RecoverWindows,
    ];

    #[test]
    fn every_item_has_a_plan() {
        for action in ALL {
            match plan(action) {
                Plan::Spawn { program, args } => {
                    assert!(
                        program.starts_with('/'),
                        "{action:?} needs an absolute path"
                    );
                    assert!(!args.is_empty(), "{action:?} needs arguments");
                }
                Plan::SystemEvents { args } => assert_eq!(args[0], "-e"),
                Plan::NimbleSettings | Plan::RecoverWindows => {}
            }
        }
    }

    #[test]
    fn confirming_items_ask_macos_and_instant_ones_do_not() {
        for (action, event) in [
            (AppleAction::Restart, "aevtrrst"),
            (AppleAction::ShutDown, "aevtrsdn"),
            (AppleAction::LogOut, "aevtlogo"),
        ] {
            let Plan::Spawn { program, args } = plan(action) else {
                panic!("{action:?} should run a program");
            };
            assert_eq!(program, "/usr/bin/osascript");
            assert!(args.iter().any(|arg| arg.contains(event)));
        }
        assert_eq!(
            plan(AppleAction::Sleep),
            Plan::Spawn {
                program: "/usr/bin/pmset",
                args: &["sleepnow"]
            }
        );
    }

    #[test]
    fn force_quit_and_lock_screen_ask_system_events_to_press_the_system_keys() {
        let Plan::SystemEvents { args } = plan(AppleAction::ForceQuit) else {
            panic!("Force Quit should ask System Events");
        };
        assert_eq!(
            args[1],
            "tell application \"System Events\" to key code 53 using {option down, command down}"
        );
        let Plan::SystemEvents { args } = plan(AppleAction::LockScreen) else {
            panic!("Lock Screen should ask System Events");
        };
        assert_eq!(
            args[1],
            "tell application \"System Events\" to key code 12 using {control down, command down}"
        );
    }

    #[test]
    fn explains_why_system_events_refused() {
        assert!(
            system_events_failure(
                "execution error: Not authorized to send Apple events to System Events. (-1743)"
            )
            .contains("Automation")
        );
        assert!(
            system_events_failure("osascript is not allowed to send keystrokes. (1002)")
                .contains("Accessibility")
        );
        assert_eq!(
            system_events_failure(" boom \n"),
            "System Events could not press the keys: boom"
        );
        assert_eq!(
            system_events_failure(""),
            "System Events could not press the keys."
        );
    }

    #[test]
    fn nimble_items_stay_inside_nimble() {
        assert_eq!(plan(AppleAction::NimbleSettings), Plan::NimbleSettings);
        assert_eq!(plan(AppleAction::RecoverWindows), Plan::RecoverWindows);
    }

    #[test]
    fn reads_the_model_name_from_the_hardware_profile() {
        let json =
            r#"{"SPHardwareDataType":[{"machine_name":"MacBook Pro","machine_model":"Mac15,6"}]}"#;
        assert_eq!(parse_model(json).as_deref(), Some("MacBook Pro"));
        assert_eq!(parse_model(r#"{"SPHardwareDataType":[]}"#), None);
        assert_eq!(
            parse_model(r#"{"SPHardwareDataType":[{"machine_name":" "}]}"#),
            None
        );
        assert_eq!(parse_model("not json"), None);
    }
}
