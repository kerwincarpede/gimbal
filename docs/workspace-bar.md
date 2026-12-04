# Workspace bar

On macOS, open **Nimble Settings → Workspace bar** and turn on **Show Workspace bar**. In System Settings, set **Automatically hide and show the menu bar** to **Always**. Nimble can open that setting for you. Move the pointer to the top edge to reveal the macOS menu bar: the bar on that display steps under it until you move the pointer back down. If the menu bar stays visible, the bar sits under it.

Each display has its own bar. The default is three wings on a display with a camera notch and a full-width bar elsewhere. Turn on window management from **Workspaces** to see your Workspaces in their configured order.

Select a different Workspace in the bar to switch to it. The Workspace showing on this display has a filled button and shows its name. A ring marks a Workspace showing on another display. A dot marks a Workspace with windows, while empty Workspaces are dimmer. Select the current Workspace or **+N** to open the **Workspaces overview**.

Nimble keeps tiled windows below the bar. The bar hides in a native full-screen Space and while the displays sleep. Use **Close Workspace bar** to give the space back on one display. Turn **Show Workspace bar** off and on to reopen it, or turn it off to close it on every display. To recover parked windows, choose **Bring all windows back** on the **Workspaces** page.

## Layouts and widgets

In **Workspace bar** settings, each connected display lists its own choices. They are saved by the display's macOS UUID under `bar` in `settings.toml`, so they come back when you reconnect the display.

- **Three wings**: black wings hang from the top edge. The Workspaces split around the camera, with the extra one on the left.
- **Centre wing**: one black wing holds the whole bar. It grows out from the camera notch, or from the middle of a display without a notch, and folds back when the bar hides. With **Reduce motion** on, it appears and hides at once. Panels open under the control without shifting the wing.
- **Full bar**: one black bar across the top. The camera notch disappears into it. On a display without a camera the Workspaces sit together in the centre.
- **Left rail** and **Right rail**: a full-height bar 48 points wide, with the Workspaces under a divider and the right group at the bottom. Labels stay upright. A rail stays clear of the Dock, and on a display with a camera the 32-point row under it stays clear of windows.
- **Default** picks three wings or the full bar for that display.

Widgets sit in three groups: left, centre and right. The **Front app** widget is in the left group and the Workspaces widget is in the centre. For each widget you can turn it off or move it earlier or later; the order is saved with the display. Widgets that later releases add appear in the same list.

The **AI usage** widget sits in the left group and is off until you turn it on in a display's widgets. It shows the lowest balance across your AI providers as a ring and opens a panel with each provider's limits. It reads a file your own script writes and runs your **AI usage refresh command** only when you choose Refresh; see [AI usage](ai-usage.md). The command is saved as `aiUsage.refreshCommand` in `settings.toml`.

A display narrower than about 1,500 points is flagged narrow, and the Front app widget shows only the app's icon there, as it does on a rail. Every Workspace and the front app stay reachable by keyboard. If a Centre wing runs out of room, scroll sideways within either half to reach its controls. When you have more than ten Workspaces, **+N** opens the full list.

## Front app

The **Front app** widget, at the left end, shows the icon and name of the app in front. It follows the app as you switch, and macOS tells Nimble only when the app changes. Nimble itself never takes its place, so clicking the bar keeps showing the app you were using. If that app quits, the widget goes away until another app comes forward. Choose it to open a panel with:

- **The app's own menus**, as a row of chips above everything else. Choose a chip to open that menu, and an item with an arrow to open its submenu in place. Each item shows its shortcut, a check or dash when it is on, and is dimmer when the app has switched it off. Choosing an item closes the panel and presses it in the app, so it does what the same item in the native menu bar does. Nimble reads a menu only when you open it, and a submenu only when you open that.
- **Hide** and **Quit**, which do what the app's own ⌘H and ⌘Q do. An app that asks to save first still does.
- **Windows**: each window of the app, with the Workspace it is in. Choose one to switch to that Workspace and focus the window. Minimised windows are dimmer, and choosing one brings it back from the Dock first, so it joins the Workspace showing. While window management is off, the Workspace names are left out.
- **Also in** the Workspace showing on this display: the other apps that have windows there, with how many. Choose one to bring it forward.

Nimble reads the menus and windows only while the panel is open. Reading them, and pressing a menu item, needs the Accessibility permission Nimble already asks for. Without it the panel still has Hide and Quit, and an **Open Permissions** item that the same keys reach. An app with no menu bar shows no chips. If an app changes a menu between reading it and your choice, Nimble does not press the item and asks you to open the menu again. Choose an item to close the panel and run it. Press Escape, click outside the panel or switch apps to close it without running anything.

## Keep the display awake

In **Workspaces → Setup → Keys**, bind **Keep the display awake**. **Use the suggested keys…** adds `⌥ C` if it is free. While Nimble manages windows, press the key to stop the display sleeping when idle, and press it again to let the display sleep. You can also run `nimble toggle-display-awake` with or without window management. Neither needs the bar to be showing.

An amber cup appears just before the battery while the display is kept awake. Select the cup to let the display sleep again. Open **Device** from the clock, battery or volume to see how long the display has been kept awake and which key stops it, if one is available.

This works like `caffeinate -d`. It does not override closing the lid or choosing **Sleep**. Quitting Nimble lets the display sleep again.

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
- Tab and Shift+Tab also reach the front app and the readings on the right. Return or Space on the front app opens its panel, with the keyboard on its first item. Use the arrow keys, Tab, Home and End to move between items, Return or Space to run one, and Escape to close the panel. In the front app panel, Left and Right move between the menu chips, and Down opens the chosen menu with the keyboard on its first item. Inside a menu, Right opens a submenu and Left closes it, and Left or Right on the top level goes to the neighbouring menu.
- Escape, or clicking another app, also gives the keyboard back. The outline goes away when the keyboard does.

`bar-focus` reports an error when no bar is showing, for example while the display sleeps or Nimble has the bar off. It is only available on macOS.

```toml
[bar]
enabled = true

[bar.displays."37D8832A-2D66-02CA-B9F7-8F30A301B230"]
layout = "centre-wing"   # wings, centre-wing, full, rail-left or rail-right; anything else is the default
widgets = [{ id = "frontApp", enabled = true }, { id = "workspaces", enabled = true }]
```
