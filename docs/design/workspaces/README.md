# Workspaces interface design

The approved reference for the Workspaces work in [#101](https://github.com/kerwincarpede/nimble/issues/101) and the issues it unblocks. It is a design, not a description of Nimble today: each annotation is marked **new**, **changed** or **existing**.

Open [index.html](index.html) in a browser to start, or [index.dark.html](index.dark.html) for the dark theme. Every page links back to the index and to its other theme. The pages are static snapshots exported from the design canvas; change the canvas and export again rather than editing them by hand.

## Pages

| Page | Shows | Issues |
| --- | --- | --- |
| [01 First run](workspaces-off.html) | No Workspaces yet, management off, Get started | #106, #107 |
| [02 Managing](workspaces-live.html) | Focused and active Workspaces, preferred and actual display, the management strip | #106, #107, #109 |
| [03 Editing](workspace-edit.html) | New, name, colour, drag and keyboard reorder | #106 |
| [04 Rename and remove](rename-remove.html) | What a rename carries, removal destination, blocked and stale saves | #106, #102 |
| [05 Displays](displays.html) | Preferred, per-Mac and actual display; HISENSE unplugged and back; SketchyBar | #106, #109, #110 |
| [06 Layout and switching](layout-switching.html) | Tiles or Accordion, floating as a behaviour, focus only or isolated as in effect | #107, #104 |
| [07 Keys](keys.html) | Recording, conflicts, reserved keys, stop or wrap at the ends | #107, #103 |
| [08 App rules](app-rules.html) | Use layout, Float, Exclude, the overlay app, releasing parked windows | #108, #105 |
| [09 Add a rule](add-rule.html) | Last-used app, installed-app search, manual ID, what each rule means | #108 |
| [10 Settings](settings.html) | Login opt-in and its reason, permission wording, file names, menu bar | #107, #102, #110 |
| [11 Management states](manager-states.html) | Every strip state from off to recovery failure, competing tiler, other platforms | #107, #110 |
| [12 Behaviours](window-behaviours.html) | Rider float, OpenWhispr following focus, excluding a parked app | #104, #105, #108 |
| [13 Benches](bench-exclusion.html) | An excluded app in Launch, Arrange, Capture and the run result | #105, #108 |
| [14 Compact and keyboard](compact-access.html) | Narrow window, focus order, status cues that don't rely on colour | #106, #107, #108 |
| [16 Panel row](panels.html) | Resizing the list and folding it to a rail, as in Leader Cuts | #106, #107 |
| [17 Events](events.html) | Today's hooks in the app; actions when you switch to or leave a Workspace | #107, #112 |
| [Walkthroughs](walkthroughs.html) | Setup, display loss and an excluded app in a Bench, with pass criteria | #110 |

Each page also has a `.dark.html` copy.

## Decisions

The owner made these while reviewing the design. They change the issues' original wording where noted.

- **No shipped Workspaces.** A fresh install starts with an empty list; you add the Workspaces you need. Keys and **Turn on** wait until one exists. The seven Workspaces in the examples are what one person might set up.
- **The last Workspace can be removed.** Its windows stay where they are and the list returns to its first-run state. This replaces #106's guard against removing it.
- **The list is a Leader Cuts panel row.** Drag the divider to resize it, or fold it to a rail; both are remembered on this Mac.
- **No Edit as code button in the list header.** The `tiling.toml` notice on first run keeps a link to it.
- **The toolbar keeps the version and channel badge** and Nimble's own gear icon.
- **Events in two layers.** The two hooks Nimble already runs get a setup screen (#107). Actions when you switch to or leave a Workspace are a follow-up (#112), which also adds a line to the network rule in `AGENTS.md`.
- **Workspaces sits first in the toolbar**, before Benches. Nimble still opens on the last page used.
- **Rows show state, not windows.** A live window list is out of scope.
- **Direct previous and next stop at the ends** by default; each binding can switch to Wrap. Leader Cuts keep wrapping.
- **Keys follow the Workspace, not its position.** Reordering never retargets a key; a button renumbers digit keys to match the order.
- **After a display comes back**, the built-in display returns to its last active Workspace.

## Reading the pages

- Pink numbered markers match the notes column on the right of each page.
- **Focused** is a filled dot, **active** is a ring, and every status pairs its colour with a shape and a word.
- Examples are synthetic: HISENSE is the main display, the built-in display is the second, <kbd>⌥</kbd> and a digit switches, and <kbd>⌥</kbd> <kbd>⇧</kbd> and a digit sends and follows.
- Tokens, type and components match `src/nimble/src/App.css`. `nimble.css` copies those tokens and adds only what the mockups need.
