# Workspace bar

On macOS, open **Nimble Settings → Workspace bar** and turn on **Show Workspace bar**. In System Settings, set **Automatically hide and show the menu bar** to **Always**. Nimble can open that setting for you. Moving the pointer to the top edge still reveals the macOS menu bar.

Each display has its own bar. The default is three wings on a display with a camera notch and a full-width bar elsewhere. Turn on window management from **Workspaces** to see your Workspaces in their configured order.

Select a Workspace in the bar to switch to it. The Workspace showing on this display has a filled button and shows its name. A ring marks a Workspace showing on another display. A dot marks a Workspace with windows, while empty Workspaces are dimmer. When the row runs out of room, **+N** opens the main **Workspaces** page.

Nimble keeps tiled windows below the bar. The bar hides in a native full-screen Space and while the displays sleep. Use **Close Workspace bar** to give the space back on one display. Turn **Show Workspace bar** off and on to reopen it, or turn it off to close it on every display. To recover parked windows, choose **Bring all windows back** on the **Workspaces** page.

## Layouts and widgets

In **Workspace bar** settings, each connected display lists its own choices. They are saved by the display's macOS UUID under `bar` in `settings.toml`, so they come back when you reconnect the display.

- **Three wings**: black wings hang from the top edge. The Workspaces split around the camera, with the extra one on the left.
- **Full bar**: one black bar across the top. The camera notch disappears into it. On a display without a camera the Workspaces sit together in the centre.
- **Left rail** and **Right rail**: a full-height bar 48 points wide, with the Workspaces under a divider and the right group at the bottom. Labels stay upright. A rail stays clear of the Dock, and on a display with a camera the 32-point row under it stays clear of windows.
- **Default** picks three wings or the full bar for that display.

Widgets sit in three groups: left, centre and right. The Workspaces widget is in the centre. For each widget you can turn it off or move it earlier or later; the order is saved with the display. Widgets that later releases add appear in the same list.

A display narrower than about 1,500 points is flagged narrow. Every Workspace stays reachable by keyboard.

## Keyboard

Run `nimble bar-focus`, or press a key bound to it, to move the keyboard to the bar on the display with the focused window. Nimble stays in the background, so the app in front keeps its place. **Use the suggested keys** in **Workspaces → Setup → Keys** adds `"Alt+B" = "bar-focus"` when ⌥ B is free and keeps a key you already bound.

```toml
[shortcuts.direct]
"Alt+B" = "bar-focus"
```

- A white outline marks the Workspace the keyboard is on. It starts on the current Workspace and stays apart from the fill and ring that show which Workspaces are showing.
- The arrow keys, Tab and Shift+Tab move it to every Workspace and the **+N** count, wrapping at the ends. Home and End jump to the first and last.
- Return or Space switches to that Workspace, or opens the **Workspaces** page from **+N**, and gives the keyboard back to the app in front.
- Escape, or clicking another app, also gives the keyboard back. The outline goes away when the keyboard does.

`bar-focus` reports an error when no bar is showing, for example while the display sleeps or Nimble has the bar off. It is only available on macOS.

```toml
[bar]
enabled = true

[bar.displays."37D8832A-2D66-02CA-B9F7-8F30A301B230"]
layout = "rail-left"   # wings, full, rail-left or rail-right; anything else is the default
widgets = [{ id = "workspaces", enabled = true }]
```
