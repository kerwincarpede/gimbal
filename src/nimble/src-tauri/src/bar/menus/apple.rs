//! What each Apple menu item does. Nimble cannot host the real Apple menu, so
//! each item runs the same action itself, without asking for a new permission.

use super::AppleAction;

/// A modifier held while a key chord is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Modifier {
    Command,
    Option,
    Control,
}

/// The Escape key's virtual key code.
pub(super) const ESCAPE: u16 = 0x35;
/// The Q key's virtual key code.
pub(super) const Q: u16 = 0x0C;

/// How an item is carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plan {
    /// Starts a program and does not wait for what it opens.
    Spawn {
        program: &'static str,
        args: &'static [&'static str],
    },
    /// Presses the key chord macOS itself binds to the action.
    Keys {
        modifiers: &'static [Modifier],
        key: u16,
    },
    /// Opens Nimble's own Settings.
    NimbleSettings,
    /// Brings every window back to its visible frame.
    RecoverWindows,
}

const OPEN: &str = "/usr/bin/open";
const OSASCRIPT: &str = "/usr/bin/osascript";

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
        AppleAction::ForceQuit => Plan::Keys {
            modifiers: &[Modifier::Command, Modifier::Option],
            key: ESCAPE,
        },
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
        AppleAction::LockScreen => Plan::Keys {
            modifiers: &[Modifier::Control, Modifier::Command],
            key: Q,
        },
        AppleAction::LogOut => Plan::Spawn {
            program: OSASCRIPT,
            args: LOG_OUT,
        },
        AppleAction::NimbleSettings => Plan::NimbleSettings,
        AppleAction::RecoverWindows => Plan::RecoverWindows,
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
                Plan::Keys { modifiers, .. } => assert!(!modifiers.is_empty()),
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
    fn force_quit_and_lock_screen_press_the_system_keys() {
        assert_eq!(
            plan(AppleAction::ForceQuit),
            Plan::Keys {
                modifiers: &[Modifier::Command, Modifier::Option],
                key: ESCAPE
            }
        );
        assert_eq!(
            plan(AppleAction::LockScreen),
            Plan::Keys {
                modifiers: &[Modifier::Control, Modifier::Command],
                key: Q
            }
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
