# Benches

A Bench opens the apps, folders, websites and commands you need for a project, runs its startup commands and puts each window where it belongs.

**Benches** in the toolbar shows your Benches on the left and the selected one's inspector on the right. A Bench row shows its plate, what it opens, the leader keys that reach it and a dot when something needs attention. A banner above the list says how many Benches need attention. Hover a row and press the play button to launch it without opening it.

## Making a Bench

Choose **New**. The dialogue asks **How do you want to start?**

- **From what's open now** lists the windows of the apps you have open, with the display each sits on. Every row starts unticked. Tick what to keep. Nimble adds each app and saves where its windows are for the displays you have now. Apps matched by `[[exclude]]` in `tiling.toml` are listed disabled as **Excluded · frame not saved** and never record frames. Linux Wayland sessions and macOS without the **Accessibility** permission can't see other apps' windows, so the dialogue says why and offers **Start blank**.
- **Blank** goes straight to the steps.

Then three steps, which you can jump between:

1. **Name:** the name (another Bench can't share it), one of six colours and a mark.
2. **What opens:** choose **App**, **Folder**, **Website** or **Command** to add things, then drag a handle, or press the arrow keys on it, to set the order.
3. **Arrange windows** (optional): see [Arranging windows](#arranging-windows).

The footer says what still blocks **Create Bench**, such as "Add something to open first." The new Bench is selected in the list and its inspector opens.

## Maintaining a Bench

The inspector is where you change a Bench. Changes save as you go, and the line under its name says so, or says what is wrong when a change can't be saved yet, such as a website without a full address.

- **Rename:** click the name. Another Bench can't share it.
- **Launch** opens everything; **Switch** opens missing apps and keeps already-open windows in place; **Rearrange windows** appears when the Bench has a layout for this computer. The **…** menu has **Duplicate** and **Delete**, which asks you to confirm in place.
- **What opens:** each row shows its name, what it opens and whether it is ready on this computer:
  - **Ready**.
  - **Not installed on this Mac** (or this PC, or this computer): the app ID doesn't resolve here. **Choose another app** swaps it in place; Nimble skips it when you launch.
  - **Skipped here**: the item has nothing set up for this platform.
- **Edit** shows the item's name and what it opens on this computer. Non-app items (folders, websites and commands) also show **Rerun when switching to this Bench** (`rerunOnSwitch` in `benches.toml`), which defaults to off so warm switches skip reopening tabs or running scripts unless you tick it.
- **Landing Workspace:** choose the named Workspace to select after switching, or **No landing Workspace** to leave the selection alone.
- **Windows:** a thumbnail of each display setup, with **Workspace** and **Display** pickers for each saved window. **Update from what's open** opens a window checklist, pre-ticking only this Bench's apps. Tick or untick rows, then choose **Save chosen windows**; unticked placements keep their destinations, rectangles and relative order. Ticking another app adds it to the Bench. **Adjust…** opens the arrange canvas. With no layout yet, **Capture from what's open** and **Arrange by hand…** start one.
- **Leader Cuts:** the keys that launch, switch or rearrange this Bench. **Add to Leader Cuts** picks a leader and menu, whether the key triggers **Launch**, **Switch** or **Rearrange**, and a free key on a small keyboard (suggesting the first free letter of the name). Leader Cuts saves the new key on its own; if something blocks saving, the save bar says why. With [**Save changes automatically**](leader-keys.md#saving) off, the key is saved when you choose **Save** in the save bar.
- **Activity:** the last few launches, switches and rearranges, such as "Today 09:12 · 4 of 4 opened" or "Today 09:15 · Switched · 4 of 4 ready". Activity is kept in Nimble's app data folder on this computer, never in the configuration folder, and is never sent anywhere.

## What each thing opens

| Type | How you add it |
| --- | --- |
| **App** | Search the apps installed on this computer, or choose **Enter an app ID by hand**: a bundle ID on macOS, an App ID or the path to an `.exe` on Windows, or a desktop entry ID on Linux. |
| **Folder** | **Choose folder…** opens the system picker, or type the path. It opens in Finder, File Explorer or Files. |
| **Website** | A full address, such as `https://example.com`. Nimble hands it to your browser, or to the app that owns it, such as `raycast://` links with their arguments unchanged. **Add another website** turns it into a list of up to 50 addresses, opened one after another in the order shown, as tabs in your browser: reorder them with the arrows, or paste several addresses at once, one per line. |
| **Command** | A shell script, with an optional folder to run it in. Under **Advanced**, how long it may run (up to an hour), how much output to keep (up to 1 MB) and its environment. |

Commands run as written when you launch the Bench, press their key, or tick **Rerun when switching to this Bench**. Importing a configuration never runs anything by itself.

## Bench configuration

New Benches live in `benches.toml` in the configuration folder shown in **Settings → Configuration** (`~/.config/nimble` unless you choose another). Each Bench is a `[[profiles]]` table, matched by its `id`, so saving one keeps the comments on the others. The editor saves `landingWorkspace` and per-placement `workspace` for [Workspace targets on macOS](#workspace-targets-on-macos), plus `rerunOnSwitch` (non-app item IDs to rerun on switch). **Edit as code** on the **Benches** page or in **Settings → Configuration** opens the file with highlighting and line-by-line problems. Benches are included when you change the folder, import or export, or open the last good copy. A Bench that can't be read is marked in the list so you can fix or delete it; the others keep working.

An upgrade keeps using `workspaces.toml` when that file already exists. Existing `landingDesk` and per-placement `desk` keys still work. Saves keep their spelling, including in files linked from your dotfiles. Exports keep the original filenames and contents. Keep only one Bench file in the folder and one spelling for each target. If both filenames are present, Nimble reports the conflict in **Benches** and **Settings → Configuration**. You can still load and save other configuration files. Move one of the Bench files out of the folder before exporting.

Choose **Rename to benches.toml** in **Settings → Configuration** to rename an ordinary `workspaces.toml` file. The contents stay the same. To undo, rename it back in your file manager. For a file managed by Stow, rename the source and update the link yourself so they agree. Keep the old name while sharing the folder with an older Nimble that uses it.

## Arranging windows

Each Bench can store one display setup per set of displays, per platform, such as a laptop on its own and a laptop with a monitor.

- **Display setups:** the tabs above the canvas. **Use connected displays** adds a setup for the displays you have now. Nimble identifies displays by stable IDs (the macOS display UUID, the Windows display device ID, or the X11 RandR output name). When you launch or switch, an exact match for the connected displays wins; otherwise Nimble chooses the closest saved setup and reports a tie instead of moving windows at random.
- **The canvas** draws the setup's displays to scale and in position. Pick an app, then a preset: **Full**, **Left half**, **Right half**, **Left third**, **Centre third**, **Right third** and the four quarters. Click a display to move the window there.
- **Workspace** chooses a configured name from `[workspaces]` in `tiling.toml`, or **No Workspace** to clear the assignment. **Display** chooses a display in the saved setup. The canvas shows the Workspace name beside each app. These pickers also appear in the inspector.
- **Landing Workspace** chooses where to land after switching. **No landing Workspace** clears it.
- **Exact position** holds the precise rectangle as percentages of the display's usable work area (offset `0–100%`, size `1–100%`), and an optional exact **Window title**. Leave the title empty for apps with one window. Same-app placements with empty or duplicate titles show a warning: they remain saved and editable, but are skipped when running the Bench until their selectors are distinct.
- **Unavailable targets:** disconnected displays and Workspace names no longer configured show warnings without discarding saved values. If Workspace names cannot be read, existing targets are kept. When routing is unavailable, Nimble uses the per-display geometry where possible. If the saved display is disconnected, it uses the window's current display (or the primary display) and reports **Fallback display**.
- **Excluded apps:** apps matched by `[[exclude]]` in `tiling.toml` are drawn dashed on the Arrange canvas with a warning, and marked **Excluded · not positioned** in **Windows**, **Launch**, **Switch**, **Rearrange**, **Reapply** and the Leader Rearrange overlay. Their saved Bench slots and rectangles stay in `benches.toml`, so removing the rule brings placement back. The Arrange warning's **Open App rules** link opens **Workspaces › App rules**, where you change or remove the rule.

## Launching, switching and rearranging

- **Launch** opens or reuses each item in order and restores the matching layout. A Bench can still launch excluded apps. It skips moving, resizing, routing and focusing their windows on macOS, Windows and Linux X11, even when window management is off or paused. User-configured Wayland compositor commands run outside Nimble's exclusion enforcement.
- **Switch** switches warmly to the Bench: apps that already have open windows stay in place (**✓ Already running · kept in place**), missing apps launch and are placed into the saved layout, and non-app items stay as they are (**Skipped · stays as is**) unless ticked with **Rerun when switching to this Bench**. Nimble tracks the session's current and previous Bench for **Previous Bench** (`nimble bench-back`) and **Reapply Bench** (`nimble bench-reapply`). Switching again supersedes an in-flight switch cleanly without stealing focus back from the newer Bench.
- **Rearrange windows** moves windows that are already open into the layout and launches nothing. An active **Launch** or **Rearrange** refuses overlapping runs until finished or cancelled.
- Progress shows in the inspector, and as a thin bar on the list row: a tick rail fills item by item, and each item names its result: **Waiting**, **Opening…**, **✓ Opened**, **✓ Already running**, **↗ Handed to the system** (the request was accepted; it can be too early to tell whether it finished opening), **Skipped · stays as is**, **placed on** a display, **kept in place**, **fallback display**, or **! Failed** with the reason.
- For newly launched apps with a placement, Nimble waits up to 4 seconds for the window to appear. Items and placements that fail are reported one by one; Nimble carries on and never retries a command on its own.
- **Cancel** lets the current step finish, skips the rest and leaves anything already open running.
- A [leader key](leader-keys.md#bench-keys) launches, switches, goes back, reapplies or rearranges through the same path, so its progress shows here too.

## Workspace targets on macOS

A Bench can span several of Nimble's named Workspaces, across monitors. Choose each window's **Workspace** and the Bench's optional **Landing Workspace** in the editor. In the file, these are per-placement `workspace` and Bench `landingWorkspace`. Names are case-sensitive. Nimble Workspaces group windows within your current macOS Space. See [Persistent Workspaces on macOS](window-manager-cli.md#persistent-workspaces-on-macos) for monitor settings.

- **Switch**, **Previous Bench** and `nimble bench-switch` send only newly launched slot windows to their declared Workspace. Already-open windows keep their Workspace and position, even if you moved them by hand.
- **Reapply Bench** (`nimble bench-reapply`) sends every uniquely matched open slot to its declared Workspace, launching nothing. It does not select `landingWorkspace`.
- Routed windows join the Workspace's layout on its configured monitor: tiled windows join its tile tree, and floating windows stay floating with their size fitted to the target display. The selected Workspace on each monitor keeps tiling throughout a switch or reapply; saved percentage rectangles do not override routed slots.
- Only the latest switch selects `landingWorkspace` and focuses its last-focused eligible window. A window arriving late from an older switch still joins its Workspace without being raised or focused.
- Management must be enabled, unpaused, permitted and free of a detected competing tiler. Otherwise, or if a Workspace name is unknown, Nimble leaves Workspace membership unchanged, uses the saved per-monitor placement where possible and reports the reason. An unavailable Accessibility permission can prevent placement altogether.
- **Launch** and **Rearrange windows** keep their per-monitor layout behaviour and temporarily yield manager placement as `workspaceRecipe`. Workspace targets are not applied by these actions. Windows and Linux report unsupported Workspace targets and retain their existing placement behaviour, including the Wayland compositor command.

### Moving an excluded window yourself

**Exclude from management** in **Workspaces → Setup → App rules** keeps the app out of tiling, parking and saved Bench placement. Its eligible windows still belong to Workspaces. When you drag a window to another display, it joins the Workspace shown there. You can send windows individually or with all windows on the current Workspace. A send to another display fits the window to the new work area.

**Workspaces** shows the reason when a key action fails. A registration warning tells you which keys Nimble could not set up. When you run the command in a terminal, its refusal appears on stderr and it exits with status 1.

### Recent command results

Choose **Settings → About → Open logs folder** to see the window manager's recent CLI and keyboard results and key registration changes. Nimble keeps the current local JSON Lines file and two backups (up to 1 MiB each) across restarts, with time, version, platform, source, verb and result code. The files omit arguments, names, identifiers, output and raw errors. See [Command diagnostics](window-manager-cli.md#command-diagnostics) for the folder on each platform. Review a file and attach it yourself if you want to share it.

### Capturing Workspace and order

Both **From what's open now** and **Update from what's open** offer **Capture Workspace and order**, off by default. Tick it to save the chosen windows' live Workspace assignments and their order in each Workspace's tiling tree, alongside their display and fallback geometry. Nimble reads the current layout while your windows stay in place. Unticked windows keep their saved placements. The landing Workspace stays the same.

This needs the macOS manager enabled, unpaused, able to read its layout and not waiting to restore parked Workspace windows. A window parked on an inactive isolated Workspace is saved with the display and rectangle it returns to, not its parked position. Nimble matches exactly one retained Accessibility element, never a title, frame or process ID. Unmanaged windows, unavailable manager state and ambiguous same-app titles show why their assignment was skipped. Their existing saved Workspace is kept, if any; a new placement gets none. Windows and Linux keep geometry capture and report Workspace capture as unavailable.

Managed windows use Workspace membership and the manager's tiling layout, not exact saved rectangles. Capture stores live tree order in the placements list. Reapply retains the existing per-app routing behaviour: it does not rebuild a global cross-app tree order. Windows already on a Workspace retain their tree positions.

## Platform capabilities and permissions

| Platform | How placement works | Limitations and permissions |
| --- | --- | --- |
| **Windows** | Per-monitor DPI-aware Win32 work areas (`EnumDisplayMonitors`) and non-activating `SetWindowPos` aligned to DWM visible frame bounds. | Minimised, maximised or elevated (administrator) windows can't be moved and are reported one by one. |
| **macOS** | AppKit `NSScreen.visibleFrame` work areas and Accessibility (`AXUIElement`) placement. | Needs **Accessibility** in **System Settings → Privacy & Security**; **Settings → Permissions** opens it. Full-screen, minimised or non-resizable windows are reported one by one. |
| **Linux (X11)** | RandR output work areas intersected with `_NET_WORKAREA`, and EWMH `_NET_MOVERESIZE_WINDOW` placement. | Needs a local X11 session and an EWMH window manager. Full-screen, minimised or maximised windows are reported one by one. |
| **Linux (Wayland)** | Wayland doesn't let apps move other apps' windows, and Nimble never falls back to XWayland. | The **Windows** section becomes a **Wayland compositor command** (for example `swaymsg` or `hyprctl`). Nimble runs it after opening everything and reports that positions can't be checked. |

Nimble works in the current desktop session only. It does not switch virtual desktops or Spaces, or manage browser tab groups.
