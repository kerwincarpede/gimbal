# Workspace bar

On macOS, open **Nimble Settings → Workspace bar** and turn on **Show Workspace bar**. In System Settings, set **Automatically hide and show the menu bar** to **Always**. Nimble can open that setting for you. Move the pointer to the top edge to reveal the macOS menu bar: the bar on that display steps under it until you move the pointer back down. If the menu bar stays visible, the bar sits under it.

Each display has its own bar. The default is three wings on a display with a camera notch and a full-width bar elsewhere. Turn on window management from **Workspaces** to see your Workspaces in their configured order.

Select a different Workspace in the bar to switch to it. The Workspace showing on this display has a filled button and shows its name. A ring marks a Workspace showing on another display. A dot marks a Workspace with windows, while empty Workspaces are dimmer. Select the current Workspace or **+N** to open the **Workspaces overview**.

Nimble keeps tiled windows below the bar. The bar hides in a native full-screen Space and while the displays sleep. Use **Close Workspace bar** to give the space back on one display. Turn **Show Workspace bar** off and on to reopen it, or turn it off to close it on every display. To recover parked windows, choose **Bring all windows back** on the **Workspaces** page.

## Layouts and widgets

In **Workspace bar** settings, each connected display lists its own choices. They are saved by the display's macOS UUID under `bar` in `settings.toml`, so they come back when you reconnect the display.

- **Three wings**: black wings hang from the top edge. The Workspaces split around the camera, with the extra one on the left.
- **Full bar**: one black bar across the top. The camera notch disappears into it. On a display without a camera the Workspaces sit together in the centre.
- **Left rail** and **Right rail**: a full-height bar 48 points wide, with the Workspaces under a divider and the right group at the bottom. Labels stay upright. A rail stays clear of the Dock, and on a display with a camera the 32-point row under it stays clear of windows.
- **Default** picks three wings or the full bar for that display.

Widgets sit in three groups: left, centre and right. The **Apple menu** widget is in the left group and the Workspaces widget is in the centre. For each widget you can turn it off or move it earlier or later; the order is saved with the display. Widgets that later releases add appear in the same list.

A display narrower than about 1,500 points is flagged narrow. Every Workspace and the Apple menu stay reachable by keyboard.

## Apple menu

The bar hides the macOS menu bar, so the **Apple menu** widget at the left end opens a panel that does what the Apple menu does. Nimble cannot host the real menu, so each item runs the same action. The header names this Mac and its macOS version.

- **About This Mac**, **System Settings…** and **App Store…** open those apps.
- **Force Quit…** and **Lock Screen** ask System Events to press the keys macOS binds to them, ⌥⌘⎋ and ⌃⌘Q, because macOS ignores keys that Nimble posts itself. The first time, macOS asks whether Nimble may control System Events; choose **OK**. If you decline, Nimble says so, and you can allow it later in **System Settings → Privacy & Security → Automation**. System Events may also need Nimble to have the Accessibility permission, which window management already asks for.
- **Sleep** puts the Mac to sleep at once.
- **Restart…**, **Shut Down…** and **Log Out…** show macOS's own confirmation first.
- Under **Nimble**, **Nimble Settings…** opens Nimble and its Settings, and **Recover windows** brings every window back to where it was.
- **Show menu bar** closes the panel, steps the bar aside and moves the pointer to the top edge, so macOS reveals its menu bar. The bar returns when the pointer moves back down. It does nothing when the menu bar already stays visible.

Choose an item to close the panel and run it. Press Escape, click outside the panel or switch apps to close it without running anything. The Apple menu works whether or not window management is on, and it shows as an icon on every display.

## Workspaces overview

The overview shows each display in its own row, starting with the display whose bar you opened. Scroll sideways to see more Workspaces. Each card shows a layout thumbnail, the window count and its shortcut if one is assigned. The current Workspace has an outline, a Workspace visible on another display is marked **Showing**, and empty Workspaces have dashed borders. Hover over a truncated name to read it in full.

Choose a card to switch and close the overview. Press Escape, select the current Workspace or **+N** again, click outside the panel, or switch apps to close it.

## Keyboard

Run `nimble bar-focus`, or press a key bound to it, to move the keyboard to the bar on the display with the focused window. Nimble stays in the background, so the app in front keeps its place. **Use the suggested keys** in **Workspaces → Setup → Keys** adds `"Alt+B" = "bar-focus"` when ⌥ B is free and keeps a key you already bound.

```toml
[shortcuts.direct]
"Alt+B" = "bar-focus"
```

- A white outline marks the Workspace the keyboard is on. It starts on the current Workspace and stays apart from the fill and ring that show which Workspaces are showing.
- The arrow keys, Tab and Shift+Tab move it to every Workspace and the **+N** count, wrapping at the ends. Home and End jump to the first and last.
- Return or Space switches to a different Workspace and gives the keyboard back to the app in front. On the current Workspace or **+N**, it opens the overview.
- In the overview, use Left and Right to move within a display row, or Up and Down to move to another row. Press Return to switch to the focused Workspace.
- Tab and Shift+Tab also reach the Apple menu and the readings on the right. Return or Space on the Apple menu opens its panel, with the keyboard on its first item. Use the arrow keys, Tab, Home and End to move between items, Return or Space to run one, and Escape to close the panel.
- Escape, or clicking another app, also gives the keyboard back. The outline goes away when the keyboard does.

`bar-focus` reports an error when no bar is showing, for example while the display sleeps or Nimble has the bar off. It is only available on macOS.

```toml
[bar]
enabled = true

[bar.displays."37D8832A-2D66-02CA-B9F7-8F30A301B230"]
layout = "rail-left"   # wings, full, rail-left or rail-right; anything else is the default
widgets = [{ id = "apple", enabled = true }, { id = "workspaces", enabled = true }]
```
