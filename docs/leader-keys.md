# Leader keys

Gimbal lets you open the root menu or any submenu from the keyboard, then step through nested menus with single keys. Everything is configured in the main window without editing JSON.

## Leader triggers

Open **Leader triggers** in the main window and choose **Add trigger** (or pick one of the suggested shortcuts if no trigger is configured yet).

Each trigger has four settings:

- **Record a key** (or **Record again**): pauses active leader captures so you can press the key or shortcut you want. Press `Escape` to stop recording without changing the key.
- **Activation**:
  - **Shortcut**: registers a global keyboard shortcut such as `Control+Alt+Space`. Works alongside normal typing and on desktops where tap/hold capture is unavailable.
  - **Tap**: opens the menu when you press and release a supported key (`Tab`, `Space`, `F1`–`F12`, or `Right Command` on macOS) on its own. Pressing another key while holding it replays the chord normally (for example, `Right Command` combinations on macOS).
  - **Hold**: opens the menu once you hold a supported key past **Hold threshold (ms)** (300 ms by default, adjustable from 1 ms to 5000 ms). A short press below the threshold delivers the original key on release, and normal modifier combinations such as `Shift+Tab` pass straight through.
- **Opens**: chooses whether the trigger opens **Root** or a specific nested submenu.

Gimbal checks triggers before you **Save** and reports duplicate keys (including equivalent modifier spellings), reserved navigation keys (`Escape`, `Backspace`, `?`), out-of-range hold thresholds, and triggers pointing at a missing menu.

### Hold behaviour and safety

- Holding a key past the threshold activates the assigned menu once and suppresses key auto-repeats and the matching release, so the trigger key does not leak into the focused application.
- Because a hold key cannot be told apart from a short press until you release it or reach the threshold, short taps are delivered on release.
- Gimbal guards its own replayed keys against reactivation. Cancelling or closing a menu releases capture without leaving keys stuck down.

## Platform capabilities

| Platform | Default trigger | Tap and hold capture | Fallback when capture is unavailable |
| --- | --- | --- | --- |
| macOS | `Right Command` (**Tap**) | Supported for `Right Command`, `Tab`, `Space` and `F1`–`F12` via a Quartz event tap. Allow Gimbal in **Accessibility** and **Input Monitoring** in System Settings. | Choose **Shortcut** to register a global shortcut instead. |
| Windows | None until you choose | Supported for `Tab`, `Space` and `F1`–`F12` via a low-level keyboard hook. Note that elevated (administrator) windows may ignore replayed keys. | Choose **Shortcut** to register a global shortcut instead. |
| Linux (X11) | None until you choose | Supported for `Tab`, `Space` and `F1`–`F12` via passive root-window grabs (requires the XTest extension and XKB detectable auto-repeat). | If another desktop binding already claims the key, Gimbal reports the conflict so you can pick another key or choose **Shortcut**. |
| Linux (Wayland) | None until you choose | Not supported: Wayland compositors do not allow arbitrary tap or hold key capture. **Tap** and **Hold** are disabled and Gimbal offers a configurable **Shortcut** instead. | Gimbal registers **Shortcut** triggers through the XDG GlobalShortcuts portal (approve them in your desktop prompt and manage them in desktop keyboard settings). If your desktop has no shortcuts portal or declines a shortcut, add a desktop shortcut that runs `gimbal --leader` to open the root menu. |

If you import a configuration containing a **Tap** or **Hold** trigger (or a macOS `Right Command` trigger) onto a desktop that cannot capture it, Gimbal keeps the entry intact and prompts you to switch **Activation** to **Shortcut** for that desktop.

On X11, the core keyboard stream marks events sent with SendEvent but cannot
identify outside XTest events as synthetic. Desktop automation that uses
XTest can activate a configured trigger.

## Navigating the menu

When a leader trigger fires, Gimbal opens the overlay immediately and shows the current menu path (for example, `Leader › Work`).

- Press a key assigned to a submenu to enter it, or a key assigned to an action to run it.
- Press `?` to show the options at the current level (unless **Show options** is set to **Never**).
- Press `Backspace` to go up one level, or to close the overlay from the root menu.
- Press `Escape` to cancel and return focus to the previous application.
- Pressing an unassigned key shows feedback and keeps your place in the current menu.

Under **Show options**, choose **After a pause** (with **Pause (ms)** defaulting to 2000 ms; each key press resets the timer without resetting your path), **Always**, or **Never**.

## Editing menus and portable actions

Use the menu editor to organise nested menus without editing JSON:

- Choose **Add action**, **Add workspace action** or **Add menu** to add an entry with the next free key.
- Select an entry to change its **Key** and **Label**, reorder it with **↑** and **↓**, **Duplicate** it (creating fresh action IDs), **Delete** it, or **Move to** another submenu (moving or renaming a submenu updates any triggers pointing at it; deleting a submenu is blocked while a trigger still points to it).
- Choose **Preview** to test key navigation in place. Preview never executes actions.

Each action has a target per platform (**macOS**, **Windows**, **Linux**) under **Targets**:

- **Application**: macOS bundle ID, Windows executable path or App User Model ID, or Linux desktop entry ID.
- **Folder**: opens the folder in the system file manager.
- **URL**: opens a web link or custom URI scheme unchanged.
- **Command**: runs an argument list or shell script asynchronously off the main thread with optional working folder, environment variables (`NAME=value` per line), timeout (up to 1 hour) and output limit (up to 1 MiB).
- **Not available**: marks the action as unavailable on that platform without breaking other platforms.

### Workspace actions

A workspace action starts a saved [workspace profile](workspaces.md) from the menu. Choose **Add workspace action**, pick the profile under **Workspace profile**, and choose what happens under **When chosen**:

- **Activate the profile**: the same as **Activate** on the workspace page. Gimbal opens or reuses the profile's items and restores its layout.
- **Restore its layout only**: the same as **Restore layout**. Gimbal moves windows that are already open and launches nothing. The picker marks profiles with no display layout as **(no layout)**, and **Save** stays disabled until you choose one with a layout or switch to **Activate the profile**. A profile with a layout only for another platform can be saved, but restoring it on this computer is refused, and the editor says so.

The action stores only the profile's ID, so renaming the profile keeps it working. The label follows the profile you pick until you change it.

When you choose the action, the overlay closes before anything launches, so focus goes back to the window you were in. Progress, **Cancel activation** and item-level results show in the workspace section of the main window, exactly as for an activation started there. Only one activation or restore runs at a time: choosing the action while one is running shows **A workspace profile is already activating.** in the overlay and starts nothing.

If an item fails, is unavailable on this platform or is skipped after cancellation, or the layout is only partly restored or cannot be restored here (on Wayland without a compositor command, for example), the overlay opens again, centred, with a summary, however quickly the run ends. A window that was not found during a restore is reported as not placed, with the reason. The summary only shows the result. Keys typed into it never run or open anything, `Escape` closes it, and it closes by itself if you move to another window. Open the menu again with a trigger to choose another action. A profile that was deleted, damaged or replaced by an import is never swapped for another one. The overlay says it was removed, and the menu editor flags the action and disables **Save** until you choose another profile.

### Raycast commands

On an action target, choose **Use Raycast deeplink** to configure a `raycast://` command. Paste the full deeplink copied from Raycast, including any encoded `arguments` query parameter. Gimbal hands the URL to the system byte for byte so Raycast keeps its encoded arguments and shows its own confirmation; handing off a URL does not prove the target command completed.

## Configuration safety and command trust

Settings at the bottom of the window use Gimbal's shared configuration store across all features:

- **Atomic saves and recovery**: saves write atomically and keep the last clean file as `gimbal.last-good.json`, which Gimbal opens automatically if `gimbal.json` cannot be read.
- **External-edit protection**: Gimbal watches the configuration folder and checks the file revision on save and window focus. If the file changes outside Gimbal, **Save** is disabled and you can choose **Reload**.
- **Folder, import and export**: use **Choose folder…** to relocate the configuration folder, **Import…** to replace the configuration from a JSON file, and **Export…** to save a copy. Save pending edits before importing or changing folders.
- **Command trust**: commands never run until you tick **Trust this command**. Trust fingerprints are stored in Gimbal's app data folder outside the configuration folder, so importing a configuration never executes or trusts commands automatically, and editing a command requires trusting it again.
