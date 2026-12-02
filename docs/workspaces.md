# Benches

A bench opens the apps, folders, websites and commands you need for a project, runs its startup commands and puts each window where it belongs.

**Benches** in the toolbar shows your benches on the left and the selected one's inspector on the right. A bench row shows its plate, what it opens, the leader keys that reach it and a dot when something needs attention. A banner above the list says how many benches need attention. Hover a row and press the play button to launch it without opening it.

## Making a bench

Choose **New**. The dialogue asks **How do you want to start?**

- **From what's open now** lists the windows of the apps you have open, with the display each sits on. Tick what to keep. Nimble adds each app and saves where its windows are for the displays you have now. Linux Wayland sessions and macOS without the **Accessibility** permission can't see other apps' windows, so the dialogue says why and offers **Start blank**.
- **Blank** goes straight to the steps.

Then three steps, which you can jump between:

1. **Name:** the name (another bench can't share it), one of six colours and a mark.
2. **What opens:** choose **App**, **Folder**, **Website** or **Command** to add things, then drag a handle, or press the arrow keys on it, to set the order.
3. **Arrange windows** (optional): see [Arranging windows](#arranging-windows).

The footer says what still blocks **Create bench**, such as "Add something to open first." The new bench is selected in the list and its inspector opens.

## Maintaining a bench

The inspector is where you change a bench. Changes save as you go, and the line under its name says so, or says what is wrong when a change can't be saved yet, such as a website without a full address.

- **Rename:** click the name. Another bench can't share it.
- **Launch** opens everything; **Switch** opens missing apps and keeps already-open windows in place; **Rearrange windows** appears when the bench has a layout for this computer. The **…** menu has **Duplicate** and **Delete**, which asks you to confirm in place.
- **What opens:** each row shows its name, what it opens and whether it is ready on this computer:
  - **Ready**.
  - **Not installed on this Mac** (or this PC, or this computer): the app ID doesn't resolve here. **Choose another app** swaps it in place; Nimble skips it when you launch.
  - **Skipped here**: the item has nothing set up for this platform.
- **Edit** shows the item's name and what it opens on this computer. Non-app items (folders, websites and commands) also show **Rerun when switching to this bench** (`rerunOnSwitch` in `workspaces.toml`), which defaults to off so warm switches skip reopening tabs or running scripts unless you tick it.
- **Windows:** a thumbnail of each display setup. **Update from what's open** saves where this bench's windows are right now into the setup for your connected displays. **Adjust…** opens the arrange canvas. With no layout yet, **Capture from what's open** and **Arrange by hand…** start one.
- **Leader Cuts:** the keys that launch, switch or rearrange this bench. **Add to Leader Cuts** picks a leader and menu, whether the key triggers **Launch**, **Switch** or **Rearrange**, and a free key on a small keyboard (suggesting the first free letter of the name). Leader Cuts saves the new key on its own; if something blocks saving, the save bar says why. With [**Save changes automatically**](leader-keys.md#saving) off, the key is saved when you choose **Save** in the save bar.
- **Activity:** the last few launches, switches and rearranges, such as "Today 09:12 · 4 of 4 opened" or "Today 09:15 · Switched · 4 of 4 ready". Activity is kept in Nimble's app data folder on this computer, never in the configuration folder, and is never sent anywhere.

## What each thing opens

| Type | How you add it |
| --- | --- |
| **App** | Search the apps installed on this computer, or choose **Enter an app ID by hand**: a bundle ID on macOS, an App ID or the path to an `.exe` on Windows, or a desktop entry ID on Linux. |
| **Folder** | **Choose folder…** opens the system picker, or type the path. It opens in Finder, File Explorer or Files. |
| **Website** | A full address, such as `https://example.com`. Nimble hands it to your browser, or to the app that owns it, such as `raycast://` links with their arguments unchanged. **Add another website** turns it into a list of up to 50 addresses, opened one after another in the order shown, as tabs in your browser: reorder them with the arrows, or paste several addresses at once, one per line. |
| **Command** | A shell script, with an optional folder to run it in. Under **Advanced**, how long it may run (up to an hour), how much output to keep (up to 1 MB) and its environment. |

Commands run as written when you launch the bench, press their key, or tick **Rerun when switching to this bench**. Importing a configuration never runs anything by itself.

Benches live in `workspaces.toml` in the configuration folder shown in **Settings → Configuration** (`~/.config/nimble` unless you choose another). Each bench is a `[[profiles]]` table, matched by its `id`, so saving one keeps the comments on the others. Optional config-only fields include `landingDesk` and per-placement `desk` for [Workspace targets on macOS](#workspace-targets-on-macos), plus `rerunOnSwitch` (non-app item IDs to rerun on switch). **Edit as code** on the Benches page opens the file with highlighting and line-by-line problems. Benches are included when you change the folder, import or export, or open the last good copy. A bench that can't be read is marked in the list so you can fix or delete it; the others keep working.

## Arranging windows

Each bench can store one display setup per set of displays, per platform, such as a laptop on its own and a laptop with a monitor.

- **Display setups:** the tabs above the canvas. **Use connected displays** adds a setup for the displays you have now. Nimble identifies displays by stable IDs (the macOS display UUID, the Windows display device ID, or the X11 RandR output name). When you launch or switch, an exact match for the connected displays wins; otherwise Nimble chooses the closest saved setup and reports a tie instead of moving windows at random.
- **The canvas** draws the setup's displays to scale and in position. Pick an app, then a preset: **Full**, **Left half**, **Right half**, **Left third**, **Centre third**, **Right third** and the four quarters. Click a display to move the window there.
- **Exact position** holds the precise rectangle as percentages of the display's usable work area (offset `0–100%`, size `1–100%`), which keeps windows inside the visible area across scaling changes, and an optional exact **Window title** (config-only target `desk` is preserved in `workspaces.toml` and not edited in the arrange canvas). Leave the title empty for apps with one window; if several windows match, Nimble reports it and moves none of them.
- **Missing displays:** if a window's saved display is disconnected, Nimble places it on the window's current display (or the primary display) and reports **Fallback display**.

## Launching, switching and rearranging

- **Launch** opens or reuses each item in order and restores the matching layout.
- **Switch** switches warmly to the bench: apps that already have open windows stay in place (**✓ Already running · kept in place**), missing apps launch and are placed into the saved layout, and non-app items stay as they are (**Skipped · stays as is**) unless ticked with **Rerun when switching to this bench**. Nimble tracks the session's current and previous bench for **Previous bench** (`nimble bench-back`) and **Reapply bench** (`nimble bench-reapply`). Switching again supersedes an in-flight switch cleanly without stealing focus back from the newer bench.
- **Rearrange windows** moves windows that are already open into the layout and launches nothing. An active **Launch** or **Rearrange** refuses overlapping runs until finished or cancelled.
- Progress shows in the inspector, and as a thin bar on the list row: a tick rail fills item by item, and each item names its result: **Waiting**, **Opening…**, **✓ Opened**, **✓ Already running**, **↗ Handed to the system** (the request was accepted; it can be too early to tell whether it finished opening), **Skipped · stays as is**, **placed on** a display, **kept in place**, **fallback display**, or **! Failed** with the reason.
- For newly launched apps with a placement, Nimble waits up to 4 seconds for the window to appear. Items and placements that fail are reported one by one; Nimble carries on and never retries a command on its own.
- **Cancel** lets the current step finish, skips the rest and leaves anything already open running.
- A [leader key](leader-keys.md#bench-keys) launches, switches, goes back, reapplies or rearranges through the same path, so its progress shows here too.

## Workspace targets on macOS

A bench can span several of Nimble's named Workspaces (desks), across monitors. In **Edit as code**, set a placement's `desk` to a name from `[desks]` in `tiling.toml`, and optionally set the bench's `landingDesk` to the Workspace to select after switching. Names are case-sensitive. These are Nimble focus groups, not macOS Spaces. See [Persistent desks on macOS](window-manager-cli.md#persistent-desks-on-macos) for monitor settings.

- **Switch**, **Previous bench** and `nimble bench-switch` send only newly launched slot windows to their declared Workspace. Already-open windows keep their Workspace and position, even if you moved them by hand.
- **Reapply bench** (`nimble bench-reapply`) sends every uniquely matched open slot to its declared Workspace, launching nothing. It does not select `landingDesk`.
- Routed windows join the Workspace's tiling layout on its configured monitor. The selected Workspace on each monitor keeps tiling throughout a switch or reapply; saved percentage rectangles do not override routed slots.
- Only the latest switch selects `landingDesk` and focuses its last-focused eligible window. A window arriving late from an older switch still joins its Workspace without being raised or focused.
- Management must be enabled, unpaused, permitted and free of a detected competing tiler. Otherwise, or if a Workspace name is unknown, Nimble leaves desk membership unchanged, uses the saved per-monitor placement where possible and reports the reason. An unavailable Accessibility permission can prevent placement altogether.
- **Launch** and **Rearrange windows** keep their per-monitor layout behaviour and temporarily yield manager placement as `workspaceRecipe`. Workspace targets are not applied by these actions. Windows and Linux report unsupported Workspace targets and retain their existing placement behaviour, including the Wayland compositor command.

## Platform capabilities and permissions

| Platform | How placement works | Limitations and permissions |
| --- | --- | --- |
| **Windows** | Per-monitor DPI-aware Win32 work areas (`EnumDisplayMonitors`) and non-activating `SetWindowPos` aligned to DWM visible frame bounds. | Minimised, maximised or elevated (administrator) windows can't be moved and are reported one by one. |
| **macOS** | AppKit `NSScreen.visibleFrame` work areas and Accessibility (`AXUIElement`) placement. | Needs **Accessibility** in **System Settings → Privacy & Security**; **Settings → Permissions** opens it. Full-screen, minimised or non-resizable windows are reported one by one. |
| **Linux (X11)** | RandR output work areas intersected with `_NET_WORKAREA`, and EWMH `_NET_MOVERESIZE_WINDOW` placement. | Needs a local X11 session and an EWMH window manager. Full-screen, minimised or maximised windows are reported one by one. |
| **Linux (Wayland)** | Wayland doesn't let apps move other apps' windows, and Nimble never falls back to XWayland. | The **Windows** section becomes a **Wayland compositor command** (for example `swaymsg` or `hyprctl`). Nimble runs it after opening everything and reports that positions can't be checked. |

Nimble works in the current desktop session only. It does not switch virtual desktops or Spaces, integrate with AeroSpace or SketchyBar, or manage browser tab groups.
