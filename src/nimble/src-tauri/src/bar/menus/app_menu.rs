//! What the front app panel shows of an app's own menus: the titles on its
//! menu bar, and each menu's items with their state and shortcut.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use serde::Serialize;

/// One menu on the app's menu bar. Mirrors `MenuTitle` in
/// `src/bar/menus/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MenuTitle {
    /// Its place among the menu bar's items, which names it in later requests.
    pub index: usize,
    pub title: String,
}

/// A mark beside an item. Mirrors `MenuMark` in `src/bar/menus/api.ts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Mark {
    Check,
    Mixed,
}

/// One row of an open menu. Mirrors `MenuEntry` in `src/bar/menus/api.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MenuEntry {
    /// Its place in the menu, counting separators.
    pub index: usize,
    pub title: String,
    pub separator: bool,
    pub enabled: bool,
    pub mark: Option<Mark>,
    /// The shortcut as the app's menu shows it, such as `⇧⌘N`.
    pub shortcut: Option<String>,
    /// Whether choosing the row opens a submenu.
    pub submenu: bool,
}

/// What Accessibility says about one menu item, before it is tidied.
#[derive(Clone, Debug, Default)]
pub(super) struct Raw {
    pub title: String,
    pub enabled: Option<bool>,
    pub key: Option<String>,
    pub modifiers: Option<i64>,
    pub virtual_key: Option<i64>,
    pub mark: Option<String>,
    pub children: usize,
}

/// The menus the panel offers. The system's Apple menu is not the app's own,
/// and items without a title are hidden, so both are left out; the rest keep
/// their place.
pub(super) fn titles(bar: impl IntoIterator<Item = String>) -> Vec<MenuTitle> {
    bar.into_iter()
        .enumerate()
        .filter(|(index, title)| !title.is_empty() && !(*index == 0 && title == "Apple"))
        .map(|(index, title)| MenuTitle { index, title })
        .collect()
}

/// A row for one item. A separator has no title.
pub(super) fn entry(index: usize, raw: Raw) -> MenuEntry {
    MenuEntry {
        index,
        separator: raw.title.is_empty(),
        enabled: raw.enabled.unwrap_or(true) && !raw.title.is_empty(),
        mark: mark(raw.mark.as_deref()),
        shortcut: shortcut(raw.key.as_deref(), raw.modifiers, raw.virtual_key),
        submenu: raw.children > 0,
        title: raw.title,
    }
}

fn mark(mark: Option<&str>) -> Option<Mark> {
    match mark?.trim() {
        "" => None,
        "-" | "\u{2212}" | "\u{2013}" | "\u{2014}" => Some(Mark::Mixed),
        _ => Some(Mark::Check),
    }
}

/// The keys of a menu shortcut, in the order macOS shows them: Control,
/// Option, Shift, then Command. Command is on unless Accessibility says not.
fn shortcut(key: Option<&str>, modifiers: Option<i64>, virtual_key: Option<i64>) -> Option<String> {
    const SHIFT: i64 = 1;
    const OPTION: i64 = 2;
    const CONTROL: i64 = 4;
    const NO_COMMAND: i64 = 8;
    let key = key
        .and_then(|key| key.chars().next())
        .filter(|key| !key.is_control())
        .map(|key| key.to_uppercase().to_string())
        .or_else(|| virtual_key.and_then(special_key).map(str::to_owned))?;
    let modifiers = modifiers.unwrap_or(0);
    let mut keys = String::new();
    for (bit, glyph) in [(CONTROL, '⌃'), (OPTION, '⌥'), (SHIFT, '⇧')] {
        if modifiers & bit != 0 {
            keys.push(glyph);
        }
    }
    if modifiers & NO_COMMAND == 0 {
        keys.push('⌘');
    }
    keys.push_str(&key);
    Some(keys)
}

/// Keys with no character, by macOS virtual key code.
fn special_key(code: i64) -> Option<&'static str> {
    Some(match code {
        36 | 76 => "↩",
        48 => "⇥",
        49 => "Space",
        51 => "⌫",
        53 => "⎋",
        115 => "↖",
        116 => "⇞",
        117 => "⌦",
        119 => "↘",
        121 => "⇟",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(title: &str) -> Raw {
        Raw {
            title: title.into(),
            ..Raw::default()
        }
    }

    #[test]
    fn titles_leave_out_the_apple_menu_and_hidden_items_but_keep_their_places() {
        let bar = ["Apple", "Notes", "", "File", "Edit"].map(str::to_owned);
        assert_eq!(
            titles(bar),
            vec![
                MenuTitle {
                    index: 1,
                    title: "Notes".into()
                },
                MenuTitle {
                    index: 3,
                    title: "File".into()
                },
                MenuTitle {
                    index: 4,
                    title: "Edit".into()
                },
            ]
        );
        // Only the first item can be the Apple menu.
        let bar = ["Notes", "Apple"].map(str::to_owned);
        assert_eq!(titles(bar).len(), 2);
        assert!(titles([]).is_empty());
    }

    #[test]
    fn an_item_without_a_title_is_a_separator_that_cannot_be_chosen() {
        let separator = entry(2, raw(""));
        assert!(separator.separator);
        assert!(!separator.enabled);
        let item = entry(3, raw("Open…"));
        assert!(!item.separator);
        assert!(item.enabled);
        assert_eq!(item.index, 3);
        assert_eq!(item.shortcut, None);
        assert!(!item.submenu);
    }

    #[test]
    fn an_item_is_enabled_unless_accessibility_says_otherwise() {
        let mut item = raw("Paste");
        assert!(entry(0, item.clone()).enabled);
        item.enabled = Some(false);
        assert!(!entry(0, item.clone()).enabled);
        item.enabled = Some(true);
        assert!(entry(0, item).enabled);
    }

    #[test]
    fn an_item_with_children_opens_a_submenu() {
        let mut item = raw("Open Recent");
        item.children = 1;
        assert!(entry(0, item).submenu);
    }

    #[test]
    fn marks_are_checks_or_dashes() {
        assert_eq!(mark(None), None);
        assert_eq!(mark(Some("")), None);
        assert_eq!(mark(Some(" ")), None);
        assert_eq!(mark(Some("✓")), Some(Mark::Check));
        assert_eq!(mark(Some("•")), Some(Mark::Check));
        assert_eq!(mark(Some("-")), Some(Mark::Mixed));
        assert_eq!(mark(Some("\u{2212}")), Some(Mark::Mixed));
        let mut item = raw("Bold");
        item.mark = Some("✓".into());
        assert_eq!(entry(0, item).mark, Some(Mark::Check));
    }

    #[test]
    fn shortcuts_show_modifiers_in_the_order_macos_does() {
        assert_eq!(shortcut(Some("n"), Some(0), None).as_deref(), Some("⌘N"));
        assert_eq!(shortcut(Some("n"), None, None).as_deref(), Some("⌘N"));
        assert_eq!(shortcut(Some("z"), Some(1), None).as_deref(), Some("⇧⌘Z"));
        assert_eq!(
            shortcut(Some("f"), Some(4 | 2 | 1), None).as_deref(),
            Some("⌃⌥⇧⌘F")
        );
        assert_eq!(shortcut(Some("q"), Some(4), None).as_deref(), Some("⌃⌘Q"));
        assert_eq!(shortcut(Some("1"), Some(8), None).as_deref(), Some("1"));
        assert_eq!(shortcut(Some("é"), Some(0), None).as_deref(), Some("⌘É"));
    }

    #[test]
    fn shortcuts_without_a_character_use_the_virtual_key() {
        assert_eq!(shortcut(None, Some(0), Some(36)).as_deref(), Some("⌘↩"));
        assert_eq!(
            shortcut(Some(""), Some(8), Some(122)).as_deref(),
            Some("F1")
        );
        assert_eq!(
            shortcut(Some("\r"), Some(1), Some(126)).as_deref(),
            Some("⇧⌘↑")
        );
        assert_eq!(shortcut(None, Some(0), Some(9999)), None);
        assert_eq!(shortcut(None, Some(0), None), None);
        assert_eq!(shortcut(Some(""), None, None), None);
        for code in [
            36, 76, 48, 49, 51, 53, 115, 116, 117, 119, 121, 123, 124, 125, 126, 122, 120, 99, 118,
            96, 97, 98, 100, 101, 109, 103, 111,
        ] {
            assert!(special_key(code).is_some(), "{code}");
        }
    }

    #[test]
    fn an_entry_serializes_for_the_page() {
        let mut item = raw("Bold");
        item.key = Some("b".into());
        item.mark = Some("-".into());
        let json = serde_json::to_value(entry(4, item)).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "index": 4,
                "title": "Bold",
                "separator": false,
                "enabled": true,
                "mark": "mixed",
                "shortcut": "⌘B",
                "submenu": false,
            })
        );
    }
}
