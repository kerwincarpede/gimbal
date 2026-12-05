# Workspace bar

On macOS, open the **Bar** page, after **Focus** in Nimble's toolbar, and turn on **Show Workspace bar**. In System Settings, set **Automatically hide and show the menu bar** to **Always**. Nimble can open that setting for you. Move the pointer to the top edge to reveal the macOS menu bar: the bar on that display steps under it until you move the pointer back down. If the menu bar stays visible, the bar sits under it.

Each display has its own bar. The default on every display is capsules: readings float in capsules along the top, and the Workspaces sit in a black notch extension around the camera, or in a notch tab at the top centre of a display without one. Turn on window management from **Workspaces** to see your Workspaces in their configured order. Each bar lists only the Workspaces on its own display; a Workspace without a display shows on the main display. The overview still lists every Workspace.

Select a different Workspace in the bar to switch to it. The Workspace showing on this display is a white pill with its number in bold black; its name is in the tooltip and read by screen readers. Numbers follow your configured order across displays, so the second display might show 5 to 8. Workspaces with windows are bright, while empty Workspaces are dimmer. Select the current Workspace or **+N** to open the **Workspaces overview**.

Nimble keeps tiled windows clear of the bar. The bar hides in a native full-screen Space and while the displays sleep. Turn **Show Workspace bar** off to close it on every display. To recover parked windows, choose **Bring all windows back** on the **Workspaces** page.

## Layouts and widgets

On the **Bar** page, each connected display lists its own choices. They are saved by the display's macOS UUID under `bar` in `settings.toml`, so they come back when you reconnect the display.

- **Capsules**: the readings sit in capsules styled by the active [preset](#presets). The Workspaces split around the camera in the notch extension, with the extra one on the left; on a display without a camera they sit together in the notch tab. A preset can instead put the Workspaces in the first capsule on the left, always or only on displays without a camera. A saved **Three wings** choice shows capsules.
- **Centre wing**: one black wing holds the whole bar. It grows out from the camera notch, or from the middle of a display without a notch, and folds back when the bar hides. With **Reduce motion** on, it appears and hides at once. Panels open under the control without shifting the wing.
- **Full bar**: one black bar across the top. The camera notch disappears into it. On a display without a camera the Workspaces sit together in the centre.
- **Left rail** and **Right rail**: a full-height column of capsules 48 points wide, with the left group at the top and the right group at the bottom. The Workspaces stay at the notch, in a small notch tab of their own at the top centre. Labels stay upright. A rail stays clear of the Dock; on a display with a camera the row under it stays clear of windows, and elsewhere the notch tab's row does.
- **Default** uses capsules.

Nimble applies outer gaps to the area the bar leaves free on each display. **Workspaces → Setup → Spacing** shows the bar's space in the display preview.

Widgets sit in three groups: left, centre and right. The **Front app** widget is in the left group and the Workspaces widget is in the centre. For each widget you can turn it off or move it earlier or later; the order is saved with the display. Widgets that later releases add appear in the same list.

The **AI usage** widget sits in the left group, after the front app. Once you add a provider it shows on every display that has not turned it off; without providers it stays off until you turn it on. On **Bar**, add the providers to check: Claude, Codex, GitHub Copilot or Antigravity. The widget shows each provider's mark and its 5-hour session balance, 0% once a limit has run out, or just the lowest of them, and opens a panel with their limits. Nimble reuses your sign-ins and checks at the chosen interval while the widget is visible, when you open the panel and a check is due, or when you choose **Refresh**. See [AI usage](ai-usage.md).

A display narrower than about 1,500 points is flagged narrow, and the Front app widget shows only the app's icon there, as it does on a rail. Every Workspace stays reachable by keyboard. If a Centre wing runs out of room, scroll sideways within either half to reach its controls. When you have more than ten Workspaces, **+N** opens the full list.

## Presets

A preset sets how every bar looks and moves: its theme, capsules, the notch and its Workspaces, glass, shape, type and motion. Nimble ships a read-only **Default** preset. On the **Bar** page, choose a preset from **Preset**, or choose **Duplicate** to make your own copy. Your own presets can be renamed, deleted and edited; every bar follows each change as you make it.

The active preset and your presets are saved under `bar` in `settings.toml`. Numbers are stored as whole hundredths of their unit, and tracking as ten-thousandths of an em:

```toml
[bar]
preset = "Night"

[bar.presets.Night]
theme = "black"
capH = 2800   # 28 points
```

A preset without some values uses Default's.

With the **Glass** theme, Nimble places native macOS glass behind each capsule, the notch extension and the open panel: Liquid Glass on macOS 26 and later, and the system's translucent material before. Text follows the macOS light or dark appearance unless the preset sets it. Panels follow the theme.

**Capsules sit** in the preset keeps the capsules at the display's edges or gathers them beside the notch or notch tab. At the edges, the first capsule lines up with your tiled windows' left edge, and on the right the capsules stay at least **From side** in (28 points by default), clear of the dot macOS shows while recording. On a rail, **Rail sits** in the preset centres the capsule columns on the display or puts them just under the camera row. **External gap** splits the notch tab on a display without a camera around a gap, as on the built-in display.

## Panels

Rest the pointer on a reading to open its panel, or select it. A panel opened by hovering leaves the keyboard with the app you are using, moves to another reading when you hover that one, and closes when the pointer leaves the panel and its reading; select the reading to keep it open. Each panel floats 6 points clear of its capsule, wing, bar or rail, never flush against the display's side edge, with a flat near-opaque surface, a hairline edge and the preset's panel radius. Its window is sized to its content, opens at the size it last had, and scrolls only when the display is too short. The AI usage panel opens on the last readings. Press Escape or select the reading again to close it; focus goes back to the reading. Nimble reads a panel's details only while it is open.

The CPU and Memory charts show the last minute on a fixed scale: 0 to 100% for CPU, and 0 to the installed memory for Memory. Point at a chart, or focus it and use the arrow keys, Home and End, to read a sample.

- **CPU**: a chip icon and the percentage. The panel shows how busy the processor is (normal, high or very high load), the last minute of CPU use sampled every 2 seconds, with 100% and 50% gridlines, a dotted average line and its peak marked, the load on each core grouped as performance and efficiency, the ten apps using the most CPU, and **Open Activity Monitor**.
- **Memory**: the percentage in use. The panel shows used of total memory, memory pressure, the last minute of memory use on a scale up to all installed memory, how much goes to apps, wired memory, compressed memory and cached files, swap in use, the ten apps using the most memory, and **Open Activity Monitor**. On a narrow display Memory shows just its icon beside CPU.
- **Battery**: the charge, in red at 20% or less on battery and green while charging or full. The panel shows the charge with a state chip and gauge, whether it is charging, the time left, the last 12 hours as half-hour bars marked charging, on battery or low, kept only in memory, the power source, and the maximum capacity, cycle count, condition and temperature that macOS reports, read each time the panel opens. While the display is kept awake, it also shows for how long.
- **Volume**: the output's volume. The panel is titled **Sound** and shows the output's name, a volume slider, which has focus when the panel opens, and **Mute**. With more than one output, choose another to make it the default; the slider follows it.
- **Clock**: the time, and the date on wider displays. The panel shows the time, the full date and week number, and a month calendar that starts on Monday, with an ISO week number on each row. Use the arrows to page between months, and **Today** to come back. Every month shows six weeks, so the panel keeps its size.

## Front app

The **Front app** widget, at the left end, shows the icon and name of the app in front. It follows the app as you switch, and macOS tells Nimble only when the app changes. Nimble itself never takes its place, so clicking the bar keeps showing the app you were using. If that app quits, the widget goes away until another app comes forward. An app with no icon gets a plain one.

The widget only shows the app. It opens no panel and does nothing when you click it, and the keyboard skips it. Below about 1,500 points, and on a rail, it shows just the icon; the app's name is still there for screen readers and as a tooltip. It reads no windows or menus and needs no extra permission.

## Keep the display awake

In **Workspaces → Setup → Keys**, bind **Keep the display awake**. **Use the suggested keys…** adds `⌥ C` if it is free. While Nimble manages windows, press the key to stop the display sleeping when idle, and press it again to let the display sleep. You can also run `nimble toggle-display-awake` with or without window management. Neither needs the bar to be showing.

An amber cup appears just before the battery while the display is kept awake. Select the cup to let the display sleep again. Open **Battery** to see how long the display has been kept awake and which key stops it, if one is available.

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
- With a rail, the keyboard starts in the notch tab with the Workspaces. Tab from the last Workspace, or Shift+Tab from the first, moves it to the rail's readings. Among the readings, the arrow keys, Tab and Shift+Tab move past either end back to the Workspaces, and Return or Space opens a reading's panel.
- Return or Space switches to a different Workspace and gives the keyboard back to the app in front. On the current Workspace or **+N**, it opens the overview.
- In the overview, use Left and Right to move within a display row, or Up and Down to move to another row. Press Return to switch to the focused Workspace.
- Escape, or clicking another app, also gives the keyboard back. The outline goes away when the keyboard does.

`bar-focus` reports an error when no bar is showing, for example while the display sleeps or Nimble has the bar off. It is only available on macOS.

```toml
[bar]
enabled = true

[bar.displays."37D8832A-2D66-02CA-B9F7-8F30A301B230"]
layout = "centre-wing"   # wings, centre-wing, full, rail-left or rail-right; anything else is the default
widgets = [{ id = "frontApp", enabled = true }, { id = "workspaces", enabled = true }]
```
