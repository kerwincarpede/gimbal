# Leader keys

A leader is one key plus a menu of its own. Press the leader anywhere, then single keys walk its menu to open an app, folder or website, run a command, or act on a bench. You can have as many leaders as you like, for example tapping `Right ⌘` for apps and links and holding `Tab` for benches.

Everything is set up in **Leader Cuts** in the toolbar. The toolbar's **Leaders** status shows each leader's key with a live dot, which turns amber when the leader needs attention; click a key to open that leader.

## The Leader Cuts page

- **Leaders**, top left: one card per leader with its key, name, optional description, how it opens and how many items it has, such as "Tap · 14 items" or "Hold 0.3 s · empty". Click a card to switch to that leader; its **Edit** control opens the leader's settings. Once the Hyper key is enabled, **Hyper shortcuts** is one card among them, naming the Hyper key and its shortcut count, such as "⇪ Caps Lock · 3 shortcuts", with a green dot when it is active or a warning and the reason when it needs attention. Its gear opens **Configure Hyper key** without switching menus (until Hyper is set up, **Configure Hyper key** sits below **Add leader**). **Add leader** adds a leader.
  Drag either vertical divider to resize its panel. With a divider focused, use the arrow keys to resize it. Double-click the top divider to restore its default width, or the bottom divider to centre it again.
- **Keyboard map**, top right: the current menu level on your keyboard, with its keys where they sit on your desk, engraved as your platform labels them. The keyboard button in the map's header picks the keyboard, and Nimble remembers it on this computer:
  - On macOS: **MacBook keyboard**, with a short function row ending in Touch ID and half-height arrows; **Magic Keyboard**, with the function row, `F13`–`F15`, the navigation keys and arrows; or **Magic Keyboard with Numeric Keypad**, which adds the numpad, with `clear` `=` `/` `*` across the top and `F16`–`F19` above it.
  - On Windows and Linux: **Laptop**, with a short function row ending in `Ins` and `Del` and half-height arrows; **Tenkeyless**, with the function row, the navigation keys and arrows; or **Full size**, which adds the numpad.

  The map starts on the full-size keyboard. Its keys grow to fill the room the map has, across and down, up to a comfortable size, and in a small window the board scrolls sideways instead of shrinking them below a readable size. A menu key the chosen keyboard doesn't have, such as a numpad key on a laptop, is listed under **Other keys**. Short keys, such as a laptop's arrows, show only their legend; point at one to see its label. Keys that do something are filled in their kind's colour with their label; free keys are dashed. The tags above the map name each kind in its colour: click one to fade every key of another kind, and click it again to show them all. The menu path sits beside the map's title as crumbs, with the current menu highlighted. `esc` (Close) and `⌫` (Back) are striped because every menu keeps them, as it keeps `?` (Hints, shifted `/`); keys menus can't use, such as modifiers and `Caps Lock`, are dotted and faded, unless a leader opens with one (such as `Right ⌘` or `⇪ Caps Lock`). With Hyper on, the chosen key shows a small coloured, four-point mark and **Hyper** beneath its key label; click it to assign Hyper shortcuts. Shifted keys, such as `!`, have no place of their own and are listed under **Other keys**.
  - A key that opens a leader gets a ring and a tag: **Leader** in amber for this leader, the other leader's name in grey, with the shortcut's modifiers, such as `⌃⌥ Code`. A menu item on the same key stays visible and selectable. Every leader's key is listed under the map, or down its left side when the map is wide; click another leader to switch to it.
  - Click a filled key to select it. Click a dashed key to choose what it does and add it there. Clicking anywhere else, or `Esc`, closes that choice without adding anything; clicking another dashed key opens its choice instead.
  - Double-click a menu key, or choose **Open menu**, to go into it; `⌫` or a crumb goes back up.
  - Drag a filled key onto a dashed key to move it there, or onto another filled key to swap the two. `Esc` cancels a drag.
  - Right-click a filled key for **Copy**, **Cut**, **Paste** and **Delete** (and **Open menu** on a menu key). **Paste** on a filled key replaces it with the copied key; to paste on a free key, click or right-click a dashed key and choose **Paste** with the copied key's label. `⌘ C`, `⌘ X` and `⌘ V` (`Ctrl+C`, `Ctrl+X` and `Ctrl+V` on Windows and Linux) also copy and cut the selected key and paste on the chosen dashed key, else on the same key when it is free, else on a free key from its label. Copied keys keep everything in them, and can be pasted into another menu or leader while Nimble runs.
- **Menu tree**, bottom left: the whole menu with full labels. The first row shows the leader's key, then **Leader key** (or **Hyper key**) and how to use it; click it to open the leader's settings. Drag a handle to reorder an item, or drop it on a menu to move it inside; the arrow keys on a handle move it up and down. A key used twice in one menu turns both keycaps red and says so beside them.
- **Details**, a column down the bottom right: the selected cut, or **Pick a key** when no cut is selected. The divider starts centred; drag it to resize, double-click to centre it again, or use **Hide details** to fold it to a thin rail and the rail to bring it back. Nimble remembers an intentional width and whether it is folded on this computer.

The tree, the map and the details column always show the same selection.

### Saving

Leader Cuts saves each change on its own, 0.6 s after your last edit, including keys added from **Benches**. Saving stays quiet unless action is needed. When something blocks saving, such as two leaders on one key or a menu item without a label, a warning under the leaders says **Not saved** and why, and waits until you fix it. Away from Leader Cuts, such as after adding a key from **Benches**, the save bar shows the reason instead. If a save fails, it tries again after your next change. If the configuration changes outside Nimble while you have changes, saving stops and the warning offers **Reload**.

To save by hand instead, turn off **Save changes automatically** in **Settings → Leader menu**. Nimble remembers the choice on this computer. With it off, changes stay unsaved until you save them: a save bar slides up with **Discard** and **Save**, and says what blocks saving. If the configuration changes outside Nimble while you have changes, saving is blocked and the bar offers **Reload**.

## A leader's settings

A leader's settings open in a dialogue from **Add leader**, a row's **Edit** control, or the **Leader key** row at the top of the tree. **Add leader** or **Done** puts your changes into Leader Cuts, which saves them on its own, or keeps them for **Save** when **Save changes automatically** is off. **Cancel**, `Esc`, the close button or a click outside the dialogue changes nothing.

- **Leader name**. A leader needs one before you can add it.
- **Description**. Optional note shown below the leader's name in the **Leaders** list; it is never shown in the overlay menu.
- **The key:** click the large keycap (or **Change key**) and press the key you want; `Esc` stops recording without changing it or closing the dialogue. While recording, `Tab` is recorded like any other key; otherwise it moves between controls as usual. Recording pauses every leader until you finish, and closing the dialogue ends it.
- Pick a **Tap** or **Hold** key in one click under **Or choose a key**. The choices follow your desktop. **Tap** also offers `Caps Lock` when it is the Hyper key and **Quick Press** is **Does Nothing**.
- **How it opens:**
  - With **Tap**, press and release the key on its own. You can also hold it and press a letter, number or symbol from its menu to choose the item straight away. For example, if `f` is a cut on a `Space` leader, hold `Space` and press `f`. You can choose more items while the leader stays held. Unassigned combinations pass through to the app.
  - With **Hold**, hold the key to open the menu or press a key from its menu to choose the item before it opens. A short press still types the leader key. **Hold for** sets the delay from 0.1 s to 1 s (0.3 s at first).
  - **Shortcut** uses a combination such as `Ctrl+Alt+Space`. It works on every desktop, including Wayland. With Hyper on, hold the Hyper key and press another key to record the combination.
- **Try it** opens the overlay for this leader, once it is saved as you see it.
- **Key hints in this menu:** **After a pause** (with **Show after**, 0.5 s to 5 s, 2 s at first), **Always** or **Never**.
- **Remove leader** asks you to confirm. Your only leader can't be removed.

Nimble refuses two leaders on the same key (including different spellings of the same shortcut) and the keys every menu keeps (`Escape`, `Backspace`, `?`). A leader without a key yet is kept, but no key opens it until you record one.

### An empty leader

A new or empty leader asks **What should it do?** with cards that fill a starter menu in one click:

- **Benches:** one key per bench that launches it, such as `c` for Client work, and `Shift` with the same key (`C`) to rearrange the benches that have a layout. A leader still called "Leader 2" is renamed after the card.
- **Projects:** a menu for one project with keys to open its folder, open it in an editor and start its dev server. Fill in the folder, the app and the command.
- **Links:** a few web bookmarks, and a `raycast://` link on macOS.

## Menu items

Select an item to edit it:

- **Key:** click the keycap, then press a letter, number or symbol, a function key (`F1`–`F24`), `Tab`, `Space`, `Enter`, an arrow, `Insert`, `Delete`, `Home`, `End`, `Page Up`, `Page Down` or a numpad key. A numpad digit is a different key from the same digit above the letters, and a shifted key such as `!` is different from its unshifted one.
- **Label.**
- **Does:** **Open app**, **Open folder**, **Open website**, **Run command**, **Launch bench**, **Switch bench**, **Rearrange windows**, **Previous bench**, **Reapply bench** or **Open menu**, with the matching fields. These are the same pickers as [benches](workspaces.md#what-each-thing-opens), for this computer.
- The item's full key path, such as `Right ⌘` `a` `t`, and **Delete**.

Each computer sets its own target for a key, and a configuration synced or imported between computers keeps them all, so one key can open an app on macOS and a website on Windows. A key with nothing set up here does nothing on this computer.

When you choose an app on this computer, its name becomes the cut’s **Label**. If you enter an app ID, Nimble uses a matching installed app’s name, or falls back to the ID or executable name. Folders use the folder name, websites use the hostname (a list of websites adds how many more follow, such as "github.com and 2 more"), and commands use the program name. A shell expression with no single clear executable keeps **Run command**. Bench target cuts use **Launch**, **Switch** or **Rearrange** followed by the bench name; session commands default to **Previous bench** or **Reapply bench**.

Edit **Label** to keep your own name, even if you later change what the cut does; clear it to go back to automatic names. Otherwise, the name follows edits you make to its target on this computer. Loading a configuration does not rename a cut.

### Bench keys

- **Launch bench** opens a saved bench's items and restores its layout, as **Launch** does.
- **Switch bench** switches warmly: keeps open app windows in place, launches missing apps into the saved layout, and skips non-app items unless ticked with **Rerun when switching to this bench**.
- **Rearrange windows** moves windows that are already open into its layout and launches nothing; the picker marks benches with no layout.
- **Previous bench** switches back to the previous bench active in this session without picking a fixed target (`type = "bench"`, `run = "back"` in `leaders.toml`, without `profileId`).
- **Reapply bench** restores the current session bench's layout (`type = "bench"`, `run = "reapply"` in `leaders.toml`, without `profileId`).

Target cuts (**Launch bench**, **Switch bench**, **Rearrange windows**) store only the bench's ID, so renaming the bench keeps them working, and a removed bench is flagged in the menu and blocks saving until you choose another.

When you choose any bench key, the overlay closes before anything runs, so focus goes back to the window you were in unless a new window opens during activation. Progress, **Cancel** and each item's result show in **Benches**, as for an action started there. Switches supersede an in-flight switch cleanly without restoring stale focus; a running **Launch** or **Rearrange** must finish or cancel first.

## The overlay

When a leader fires, the overlay opens at once. Its header names the leader and the path, such as `Main › Apps`, with the key that opened it.

On macOS the overlay takes your keys without making Nimble the active app, as Spotlight does, so the app you were in keeps focus throughout. A window manager that follows focus, such as AeroSpace, stays on the workspace an action switched to.

On macOS the overlay is also a reminder rather than a step: it takes your keys out of sight and comes into view only when its hints are due (after the pause set in **Key hints in this menu**, at once for **Always**), when you press `?`, or when a key needs an answer, such as "Nothing on x" or a failed run. If you know the keys, tap the leader and type them, and nothing shows. With **Never**, the overlay shows only for those answers.

The overlay is a rounded panel of frosted glass: macOS and Windows blur what's behind it, and Linux shows it see-through without the blur. It comes in four styles, each with its own entrance when motion is Lively:

- **Glass list** (at first): a row for each key, with its keycap, label and type. The panel springs open and its rows slide in.
- **Key grid:** keycaps where they sit on the keyboard, over faint outlines of the letter and number keys, rippling in from the middle. Keys with no place there, such as `F5`, a numpad key or `A` beside `a`, line up below the keyboard, in an area that scrolls when there are many. A message, such as "Nothing on x", shows beside the path.
- **Dock:** a strip of labelled keycaps beside the menu's path that rises into place, its keys cascading in from the left. A long menu scrolls sideways.
- **Ring:** keys around a hub that names the menu, clockwise from the top. The keys get smaller as a menu grows, and past 12 they become bare keycaps in an outer and an inner ring (point at one to see its label). The ring spins open and its keys fly out from the centre.

Each style has its own window size. The menu shrinks to fit a screen smaller than it, and always opens on the screen.

- Press a key for a menu to go into it, or for an action to run it: the row flashes and the overlay closes.
- `?` shows the options; `Backspace` goes up a level, or closes the overlay at the top; `Escape` closes it and gives focus back to the app you were in.
- An unknown key shakes the overlay gently and says "Nothing on x"; you keep your place.
- Key hints follow the leader's own setting: **After a pause** shows the options once you stop typing for the set time, and each key restarts the wait.
- A refusal, such as an action with nothing set up for this platform, shows while the overlay is still open. A failure that comes back after it closed, such as a workspace that only partly opened, reopens it with the reason. That report only shows the result: keys never run anything from it, `Escape` closes it, and it closes by itself if you move to another window.

### Settings › Leader menu

These settings stay on this computer, in the app data folder, so an imported or synced configuration never moves the menu.

- **Style:** **Glass list** (at first), **Key grid**, **Dock** or **Ring**.
- **Where it opens:** one of nine spots on the screen, or **At the pointer**, which centres the menu on the pointer and keeps it on that screen. The centre at first.
- **Screen:** **Pointer's screen** (at first) or **Main screen**. When the chosen screen can't be found, the menu opens on the other one.
- **See-through:** how much shows through the glass, from 0% to 80% (30% at first).
- **Roundness:** the corner radius, from 0 to 28 px (16 px at first).
- **Motion:** **Lively** plays the style's entrance and shakes the menu on an unknown key; **Calm** only fades the menu and its keys in; **Off** shows it at once. When your system asks for less motion, Lively moves as Calm. Only Lively waits for the chosen row's flash before running it.
- **Hide apps already in front:** on at first, and only on macOS. A key that opens an app hides that app instead when it is already in front, so the app you used before comes back.
- **Save changes automatically:** on at first, saving Leader Cuts edits after a short pause; turn it off to review and save edits by hand with the save bar.

On Wayland, the desktop decides where windows open, so **Where it opens** and **Screen** are hidden; the style still sets the menu's size.

## Platform capabilities

| Platform | Tap and Hold | When they aren't available |
| --- | --- | --- |
| macOS | `Tab`, `Space`, `Right ⌘`, `Right ⌥`, `Right ⌃` and `F1`–`F19`. Allow **Accessibility** and **Input Monitoring** under **Settings → Permissions**. | Choose **Shortcut**. |
| Windows | `Tab`, `Space`, `Right Win`, `Right Alt`, `Right Ctrl`, `Menu`, `F1`–`F24`, `Insert`, `Pause` and `Scroll Lock`. | Apps running as administrator may refuse replayed keys. |
| Linux (X11) | `Tab`, `Space`, `Right Super`, `Right Alt`, `Right Ctrl`, `Menu`, `F1`–`F24`, `Insert`, `Pause` and `Scroll Lock`. The X server needs XTest and XKB detectable auto-repeat. | If another desktop binding claims the key, pick another key or choose **Shortcut**. |
| Linux (Wayland) | Not available: Wayland doesn't let apps watch for a tapped or held key, so **Tap** and **Hold** are disabled. | Shortcuts are registered through the desktop's GlobalShortcuts portal; approve them in your desktop's prompt and manage them in its keyboard settings. Without a portal, add a desktop shortcut that runs `nimble --leader` to open your first leader. |

On macOS a new configuration starts with one leader, **Main**, on a tap of `Right ⌘`. Elsewhere there is no leader until you add one, or choose one in first-run setup.

A **Tap** or **Hold** leader imported onto a desktop that can't capture it is kept as it is, and its settings say to choose **Shortcut** there.

On macOS, Windows and X11, [Caps Lock as Hyper](#caps-lock-as-hyper) can open a **Tap** leader when **Quick Press** is **Does Nothing**. Assigning `Right Alt` can interfere with AltGr on layouts that use it.

On X11, the core keyboard stream marks events sent with SendEvent but can't identify outside XTest events as synthetic, so desktop automation that uses XTest can activate a leader.

### Caps Lock as Hyper

On macOS, Windows and X11, choose **Leader Cuts → Configure Hyper key**, pick a key and choose **Done**. Hyper starts **Disabled**. Once enabled, the **Hyper shortcuts** row shows the key and whether it is active or needs attention. Its gear reopens the settings without switching menus.

Changes take effect straight away. The Hyper setting lives in `settings.toml`.
#### Assign Hyper shortcuts

1. In **Configure Hyper key**, choose your Hyper key, then **Done**. Choose **Hyper shortcuts** in the leaders list, or click the **Hyper** key on the map. Its coloured, four-point mark also identifies Hyper in the leaders list and toolbar.
2. Click a dashed key on the map and choose what it does: open an app, folder or website, run a command, use a bench, or open a menu. Fill in its target in the details column. Changes follow the same [saving settings](#saving) as leaders.
3. Hold Hyper and press that key. For example, assign a browser to `b`, then hold `Caps Lock` and press `B` to open it directly, without a second menu key. For a menu, release Hyper after the chord, then press a key inside the menu.

Hyper shortcuts uses the same keyboard map and selected layout as your leaders, with ordinary key labels. Changing the keyboard in either view updates the shared choice. Inside a menu, keys work as ordinary leader-menu keys. Use letters, numbers, unshifted punctuation or named keys at the top level. Uppercase and lowercase letters refer to the same physical Hyper shortcut. Nimble checks for clashes with other leaders using either Hyper modifier set.

The shortcuts follow **Include Shift** automatically and travel with your leaders in an exported or synced configuration. Disabling Hyper keeps your assignments.

Under **Configure Hyper key** you can set the following.

- **Hyper Key** offers `Caps Lock` and either side of the four modifier keys. Windows calls them `Ctrl`, `Alt`, `Shift` and `Win`. Linux uses `Super` in place of `Win`. The selected key is reserved for Hyper while enabled.
- **Quick Press** runs on a short tap of the Hyper key on its own. Choose **Does Nothing**, **Escape** or **Caps Lock**. With **Does Nothing** and `Caps Lock` selected as Hyper, a **Tap** `Caps Lock` leader opens instead. A chord runs without a Quick Press action.
- **Include Shift** is on at first. With it on, Hyper sends `⌃⌥⇧⌘` on macOS, `Ctrl+Alt+Shift+Win` on Windows and `Ctrl+Alt+Shift+Super` on X11. Turn it off to leave Shift available as a separate modifier.
- On macOS, **Secure Input Compatibility** keeps Nimble's Hyper shortcuts working in password fields and other Secure Input contexts. It reserves `Right Control` for Hyper. Other apps' Hyper shortcuts pause while Secure Input is active. During Secure Input, Nimble also absorbs `Left Control` combined with one of its Hyper shortcut keys.

Windows reserves four-modifier Hyper shortcuts with `W`, `T`, `O`, `P`, `D`, `L`, `X`, `Y` and `N` for Office. Use other keys or turn off **Include Shift**. Windows also limits replay into apps running as administrator. [Microsoft Office shortcuts](https://support.microsoft.com/en-us/office/using-the-office-key) · [Windows input injection limits](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

Windows and X11 capture the Hyper key while Nimble runs and preserve the current Caps Lock state. X11 reports a conflict if another client has already grabbed the key. macOS uses an IOKit remap to `F20` (or `Right Control` with **Secure Input Compatibility**) and a Quartz event tap. It turns Caps Lock off when it remaps that key.

Set **Hyper Key** to **Disabled** or quit Nimble to give the key back. macOS removes Nimble's mapping and leaves other mappings in place. If Nimble stops without quitting on macOS, starting it again or restarting the Mac clears the leftover mapping.

#### Hyper on Wayland with keyd

Wayland leaves keyboard capture to the compositor. You can use [keyd](https://github.com/rvaiya/keyd) to make `Caps Lock` send Hyper at the keyboard level and use the resulting combination in a Nimble **Shortcut** leader.

1. Set up keyd for your distribution and start its service. If you already have a keyd file for the keyboard, back it up and add the `[main]` binding and Hyper layer to that file. Otherwise create `/etc/keyd/nimble-hyper.conf` with the example below. The wildcard matches all keyboards. To limit it to one, replace `*` with the device ID shown by `sudo keyd monitor`.
2. Run `sudo keyd reload`. A tap of `Caps Lock` sends `Escape`. Holding it with another key sends `Ctrl+Alt+Shift+Super` with that key. For a quiet tap change `esc` to `noop`. To omit Shift remove `-S` from the layer.
3. In Nimble, set **How it opens** to **Shortcut**, record the combination by holding `Caps Lock` and pressing your chosen key, then approve the shortcut in your desktop's prompt.

```ini
[ids]
*

[main]
capslock = overload(hyper, esc)

[hyper:C-A-S-M]
```

To undo this, rename `nimble-hyper.conf` to `nimble-hyper.conf.disabled`, or restore the backup if you edited an existing configuration. Run `sudo keyd reload` again. [keyd configuration reference](https://github.com/rvaiya/keyd/blob/master/docs/keyd.scdoc)

### Hold behaviour and safety

- Holding a key past its time opens the menu once and swallows the key's auto-repeats and release, so the key doesn't leak into the app you're in.
- A hold key can't be told apart from a short press until you release it or reach the time, so short presses are delivered on release.
- Nimble guards its own replayed keys against reopening the menu. Closing a menu releases every key it held, so none are left stuck down.

## Configurations from older versions

A configuration saved before Leader Cuts had one menu and several triggers. Nimble reads it as several leaders: each trigger becomes a leader with the same key. A trigger that opened the whole menu keeps the whole menu and is called **Main**; a trigger that opened a submenu gets a copy of that submenu, named after it. When no trigger opened the whole menu, it is kept too, as a first leader called **Main** with no key yet. Every leader keeps the old hint setting. Nothing changes on disk until you save.

## Configuration safety

- **Files:** leaders live in `~/.config/nimble/leaders.toml` (`%USERPROFILE%\.config\nimble` on Windows). Each leader is a `[leaders.<id>]` table; `[leaders.<id>.menus]` gives each submenu's label by its chord, and `[leaders.<id>.keys]` says what each chord does. A chord is the keys you press, separated by spaces:

  ```toml
  [leaders.main]
  name = "Main"

  [leaders.main.menus]
  o = "Open"

  [leaders.main.keys]
  "o w" = { type = "workspace", label = "Work", profileId = "work", mode = "launch" }
  "o s" = { type = "workspace", label = "Switch Work", profileId = "work", mode = "switch" }
  "o p" = { type = "bench", label = "Previous bench", run = "back" }
  ```

- **Short forms:** a chord can just open a link, run a script, open an app or a folder: `b = { url = "https://example.com" }`, `r = { run = "make", label = "Build" }`, `a = { app = "com.apple.Safari" }` or `f = { folder = "~/Projects" }`. Nimble fills in the rest, and an action needs no `id`; saving keeps them as you wrote them.
- **Comments survive:** saving in Leader Cuts changes only the values you changed, so your comments, order and layout stay.
- **Settings:** the menu look, Hyper key, update channel, Start at login, autosave, theme, text size, keyboard and each Workspace's display (`workspaceDisplays`) all live in `settings.toml`:

  ```toml
  textScale = 125
  keyboard = "macbook"
  workspaceDisplays = { Code = "DELL U2720Q" }
  ```

  Earlier releases kept the settings that belonged to one computer in `computers.toml`. Nimble copies this computer's entry into `settings.toml` once, leaves `computers.toml` as it is and no longer reads it.

- **Dotfiles:** link `~/.config/nimble` to a folder in your dotfiles repository. The folder holds only your four files, so there is nothing to ignore. Nimble keeps the link and writes through it.
- **Atomic saves and recovery:** saves are atomic, and Nimble keeps the last clean copy in its own data folder, not yours, and opens it if `leaders.toml` can't be read. Leader Cuts then says which line has the mistake and saves nothing to the file until you fix it, in your editor, so your comments and half-made edits are never overwritten.
- **Outside edits:** Nimble watches the configuration folder, reloads a file when it changes and checks it when you save and when the window comes back to the front.
- **Editing the files:** **Open in editor** in Leader Cuts opens `leaders.toml` in VS Code when it is installed, and otherwise in your computer's text editor. Nimble reloads the file when you save it. If the file has a mistake, Leader Cuts names the line and column and keeps using the last good copy until you fix it.
- **Folder, import and export:** **Settings → Configuration** lists the files, with **Open in VS Code** (or **Open in editor** when VS Code isn't installed) for each, and has **Change…**, **Show in Finder** (or File Explorer, or Files), **Open in VS Code** for the whole folder when VS Code is installed, **Import…** (a zip), **Import folder…** and **Export…** (a zip of every file). Save or discard Leader Cuts changes before importing or changing the folder.
- **Commands:** a command runs exactly as written when you press its key. Importing a configuration never runs anything by itself.
