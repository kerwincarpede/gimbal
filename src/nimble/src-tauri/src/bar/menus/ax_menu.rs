//! Reads an app's menus through Accessibility and presses their items. A menu
//! is named by its path: the index of a menu bar item, then the index of an
//! item in that menu, then of an item in its submenu, and so on.

use core_foundation::base::CFType;

use super::app_menu::{self, MenuEntry, MenuTitle, Raw};
use super::windows::{application, attribute, elements, flag, number, perform, text};
use crate::runtime::permissions::{self, PermissionState};

const NEEDS_ACCESSIBILITY: &str = "Allow Nimble in Accessibility settings to use this menu.";
const CHANGED: &str = "The menu changed. Open it again.";

fn allowed() -> bool {
    permissions::current().accessibility == PermissionState::Allowed
}

/// The items one level down: the menu bar's items for an empty path, or the
/// items of the menu that the last step of the path opens. A menu bar item or
/// a submenu item holds one menu, which holds the items.
fn level(pid: i32, path: &[usize]) -> Option<Vec<CFType>> {
    let app = application(pid)?;
    let bar = attribute(&app, "AXMenuBar")?;
    let mut items = elements(&bar, "AXChildren");
    for step in path {
        let item = items.get(*step)?;
        let menu = elements(item, "AXChildren").into_iter().next()?;
        items = elements(&menu, "AXChildren");
    }
    Some(items)
}

/// The item a path names, which is the last step in the items before it.
fn item(pid: i32, path: &[usize]) -> Option<CFType> {
    let (last, before) = path.split_last()?;
    level(pid, before)?.into_iter().nth(*last)
}

/// The titles on the app's menu bar. Empty without Accessibility, or when the
/// app has no menu bar.
pub(super) fn titles(pid: i32) -> Vec<MenuTitle> {
    if !allowed() {
        return Vec::new();
    }
    let bar = level(pid, &[]).unwrap_or_default();
    app_menu::titles(
        bar.iter()
            .map(|item| text(item, "AXTitle").unwrap_or_default()),
    )
}

/// The items of the menu at `path`, read as it opens.
pub(super) fn items(pid: i32, path: &[usize]) -> Result<Vec<MenuEntry>, String> {
    if !allowed() {
        return Err(NEEDS_ACCESSIBILITY.into());
    }
    if path.is_empty() {
        return Err(CHANGED.into());
    }
    let items = level(pid, path).ok_or(CHANGED)?;
    Ok(items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            app_menu::entry(
                index,
                Raw {
                    title: text(item, "AXTitle").unwrap_or_default(),
                    enabled: flag(item, "AXEnabled"),
                    key: text(item, "AXMenuItemCmdChar"),
                    modifiers: number(item, "AXMenuItemCmdModifiers"),
                    virtual_key: number(item, "AXMenuItemCmdVirtualKey"),
                    mark: text(item, "AXMenuItemMarkChar"),
                    children: elements(item, "AXChildren").len(),
                },
            )
        })
        .collect())
}

/// Presses the item at `path`. The title guards against a menu that changed
/// since it was read, so a different item is never pressed.
pub(super) fn press(pid: i32, path: &[usize], title: &str) -> Result<(), String> {
    if !allowed() {
        return Err(NEEDS_ACCESSIBILITY.into());
    }
    let item = item(pid, path).ok_or(CHANGED)?;
    if text(&item, "AXTitle").unwrap_or_default() != title {
        return Err(CHANGED.into());
    }
    if flag(&item, "AXEnabled") == Some(false) {
        return Err("This item is not available.".into());
    }
    perform(&item, "AXPress")
        .then_some(())
        .ok_or_else(|| "The app did not run this item.".into())
}
