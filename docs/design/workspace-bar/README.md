# Workspace bar

The Workspace bar replaces the macOS menu bar with Nimble's own. The left group holds the Apple menu, the front app and AI usage. The Workspaces sit around the camera on a MacBook, or in the centre on an external display. System and device readings sit on the right. Each display chooses one of four layouts: three wings, a full black bar, or a rail on the left or right.

The images use sample readings and the seven Workspaces from the daily-driver setup: 1–5 on the HISENSE display and 6–7 on the built-in display.

## Layouts

### Three wings

The default on a notched MacBook. Three black wings hang from the top edge, with small inward curves where they meet it, like the notch itself. The left and right wings fit their contents. The centre wing stays centred on the camera, with 1–4 to its left and 5–7 to its right. The desktop shows through the gaps between the wings.

![Three wings on a MacBook Pro, with Workspace 6 current on this display and Workspace 2 showing on HISENSE](images/three-wings.png)

### Full black bar

One black band across the top edge. On a MacBook the notch disappears into it. On an external display the Workspaces sit together in the centre. Panels drop from under the band, next to the control that opened them.

![Full black bar on a MacBook Pro with the front app panel open](images/full-bar-macbook.png)

![Full black bar on an external display with the Device panel open](images/full-bar-external.png)

### Side rails

A full-height black rail, 48 points wide, on the left or right edge of any display. From the top: the Apple menu, the front app, the AI ring, a divider, then the Workspaces straight after. CPU, memory, battery, volume and the clock sit at the bottom. Labels stay upright. Panels slide out from the rail's inner edge, level with the control that opened them. On a notched MacBook the 32-point row under the camera stays clear of windows.

![Left rail on an external display with the Workspaces overview open](images/rail-left-external.png)

![Right rail on a MacBook Pro with AI usage open](images/rail-right-macbook.png)

## Panels

Each display shows one panel at a time. It grows out of the wing, bar or rail that owns it: the left group's panels from the left, the Workspaces overview from the centre, and System and Device from the right.

### Workspaces overview

Click the current Workspace to open it. Every Workspace appears as a thumbnail of its layout, grouped by display with this display first. Each card shows the window count and its key (`⌥ 1`–`⌥ 7`). The current Workspace is outlined, the one showing on the other display is marked **Showing**, and empty Workspaces are dashed.

![Workspaces overview below the notch](images/three-wings-workspaces.png)

### AI usage

The bar shows the lowest balance across providers as a ring and a percentage. The panel lists each provider's limits with the balance left and the reset time.

Every limit has a **pace** marker: a white line at the balance you'd have left if you used it evenly until it resets. Nimble works it out from the time until reset and the length of the window. A bar left of its line turns amber whatever the balance, and the provider shows a warning such as "Weekly is 18% behind pace. At this rate it runs out on Saturday."

A stale reading dims and shows its age. A provider with no reading says so.

![AI usage panel with pace markers and a behind-pace warning](images/three-wings-ai.png)

### System

CPU use over the last minute, sampled every 2 seconds, with per-core load. Memory used, broken into apps, wired, compressed and cached files, with memory pressure. The three busiest apps, and **Open Activity Monitor**.

![System panel with the CPU chart and memory breakdown](images/three-wings-system.png)

### Apple menu, front app and Device

- **Apple menu** repeats the usual items (**About This Mac**, **System Settings…**, **Force Quit…**, **Sleep**, **Restart…**, **Shut Down…**, **Lock Screen**, **Log Out…**) and adds **Nimble Settings…**, **Recover windows** and **Show menu bar**.
- **Front app** shows the app's own menus, its windows with the Workspace each is in, and the other apps in the current Workspace. It also has **Hide** and **Quit**.
- **Device** shows the time and this week, battery charge and time left, and volume with mute and the output device.

![Apple menu, front app, AI usage, System and Device panels side by side](images/panels.png)

## Keep the display awake

A hidden feature with no switch. `⌥ C` turns it on and off. While it is on, an amber cup sits next to the battery in every layout, and the Device panel says how long it has been on. When it is off, nothing shows. Clicking the cup turns it off.

It does what `caffeinate -d` does: Nimble asks macOS to keep the display from sleeping until you turn it off or quit Nimble. It replaces the `toggle-caffeinate.sh` script and its SketchyBar icon.

## States and edge cases

![Workspace, AI usage and device states, narrow displays, more than ten Workspaces and named Workspaces](images/states.png)

## Type

The bar and its panels use Geist for text and figures and Geist Mono for keys, paths and section labels. Every reading uses tabular figures, so numbers don't shift as they update. Large numbers get lighter as they grow. The bar keeps the 13-point size of the macOS menu bar.

![Type scale from the 46-point clock to 10-point mono labels](images/type.png)

## Behaviour to ship

- **Menu bar.** The bar takes the place of the macOS menu bar, so it needs **Automatically hide and show the menu bar** set to **Always**. Nimble can't host the real Apple menu or an app's menus: the Apple menu panel runs the same actions, and the front app panel opens the app's own menus through Accessibility. **Show menu bar** reveals the native one.
- **Workspaces.** Read the configured order, names and displays. Every bar shows every Workspace. Fill the current Workspace on this display, ring the one showing on the other display, mark Workspaces with windows with a dot, and dim empty ones. Keyboard focus is a white outline, separate from selection. Split the list around the camera with the extra item on the left for odd counts. Fit up to five on each side, then turn the last slot into a count (**+3**) that opens the overview. When Workspaces have names, the current one shows its name. Click or keyboard activation uses Nimble's existing switch action, and the bar follows switches made elsewhere.
- **Panels.** One per display. Escape, or clicking the control again, closes it. The owning wing grows into the panel over 260 ms with `--ease`. Under reduced motion it appears at once. Passive updates never take focus from the front app.
- **AI usage.** Read versioned local widget data from `~/.config/nimble/widgets/ai-usage.json`. Opening the panel never starts an account lookup. **Refresh** runs a command you configure, which Nimble's network rule already allows. Nimble makes no network request of its own for this.
- **Display awake.** A built-in command bound to `Alt+C` in `tiling.toml`. It holds a macOS power assertion that stops the display sleeping, released when you turn it off or Nimble quits.
- **Narrow displays.** Below about 1,500 points, the app name folds to its icon, and the date and the memory reading move into their panels. The current Workspace, every slot and every panel stay reachable by keyboard. Nothing overlaps the notch or the Dock.
- **Per display.** Choose the layout (three wings, full bar, left rail or right rail) and enable, reorder or hide widgets for each display. Each display keeps its own selection, including after reconnecting.
- **Recovery.** Closing or disabling the bar releases its reserved space and leaves windows recoverable. Keep the existing recovery command and isolation journal.

## Acceptance

1. Try each layout on a notched MacBook and an external display. Compare the closed bar, the current Workspace and each panel. Change the external display's Workspace and reconnect it.
2. Check that every Workspace and widget stays reachable at narrow widths. Repeat with an even number of Workspaces, more than ten, long names and empty Workspaces. Keyboard focus, selection, the other display's Workspace and stale readings must look different.
3. Change mute, volume, power source and quota freshness. Each summary must match its panel. Move a limit behind pace and check the bar turns amber with a warning. Opening a panel must use local data only.
4. Toggle display awake with `⌥ C` and by clicking the cup. The display must not sleep while it is on, and the cup must disappear when it is off or Nimble quits.
5. Check both rails, the native menu bar reveal, full-screen apps and closing panels. Closing or disabling the bar must release reserved space and leave windows recoverable.

## Open questions

- Should the whole app move to Geist and Geist Mono, or only the bar? Moving everything means updating `docs/standards/design.md` and the font tokens in `App.css`.
- The amber cup uses Nimble's signal colour, which `design.md` keeps for leader keys. Should the guide allow it for key-toggled states?
