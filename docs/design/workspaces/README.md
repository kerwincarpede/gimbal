# Workspaces interface design

The approved reference for the Workspaces work in [#101](https://github.com/kerwincarpede/nimble/issues/101) and the issues it unblocks. It is a design, not a description of Nimble today: each annotation is marked **new**, **changed** or **existing**.

Open [index.html](index.html) in a browser to start, or [index.dark.html](index.dark.html) for the dark theme. Every page links back to the index and to its other theme.

## Pages

| Page | Shows | Issues |
| --- | --- | --- |
| [01 First run](workspaces-off.html) | No Workspaces yet, management off, Get started, the upgrade notice | #106, #107 |
| [02 Managing](workspaces-live.html) | Focused and active Workspaces, preferred and actual display, the management strip | #106, #107, #109 |
| [03 Editing](workspace-edit.html) | New, name, colour, drag and keyboard reorder | #106 |
| [04 Rename and remove](rename-remove.html) | What a rename carries, removal destination, the last Workspace, blocked and stale saves | #106, #102 |
| [05 Displays](displays.html) | Preferred, per-Mac and actual display; HISENSE unplugged and back; SketchyBar | #106, #109, #110 |
| [06 Layout and switching](layout-switching.html) | Tiles or Accordion, floating as a behaviour, focus only or isolated as in effect | #107, #104 |
| [07 Keys](keys.html) | Recording, conflicts, reserved keys, stop or wrap at the ends | #107, #103 |
| [08 App rules](app-rules.html) | Use Workspace layout, Float, Exclude, the overlay app, releasing parked windows | #108, #105 |
| [09 Add a rule](add-rule.html) | Last-used app, installed-app search, manual ID, what each rule means | #108 |
| [10 Settings](settings.html) | Login opt-in and its reason, permission wording, file names, menu bar | #107, #102, #110 |
| [11 Management states](manager-states.html) | Every strip state, no Workspaces, competing tiler, Windows and Linux | #107, #110 |
| [12 Behaviours](window-behaviours.html) | Rider float, OpenWhispr following focus, excluding a parked app | #104, #105, #108 |
| [13 Benches](bench-exclusion.html) | An excluded app in Launch, Arrange, Capture and the run result | #105, #108 |
| [14 Compact and keyboard](compact-access.html) | Narrow window, focus order, status cues that don't rely on colour | #106, #107, #108 |
| 15 Dark theme | Every page's `.dark.html` copy | all |
| [16 Panel row](panels.html) | Resizing the list and folding it to a rail, as in Leader Cuts | #106 |
| [17 Events](events.html) | Today's hooks in the app; actions when you switch to or leave a Workspace | #107, #112 |
| [18 Spacing](spacing.html) | Gaps between windows and around the edge, per display, as in AeroSpace | #107 |
| [Walkthroughs](walkthroughs.html) | Setup, display loss and an excluded app in a Bench, with pass criteria | #110 |

## Decisions

The owner made these while reviewing the design. Where they change an issue's original wording, the issue has been updated.

- **No shipped Workspaces for new installs.** A fresh install starts with an empty list; you add the Workspaces you need. The seven in the examples are what one person might set up.
- **Upgrades keep today's seven.** Nimble currently has seven built-in Workspaces when `tiling.toml` has none. An install that relied on them gets them written into `tiling.toml` once, with their displays and the overlay, so keys, Bench targets and parked windows keep working (#106).
- **Management works with no Workspaces.** Each display then tiles its windows as one group, as Nimble does for a display without Workspaces today. **Turn on** is available on first run, and removing the last Workspace leaves management running that way.
- **A rename carries keys, Bench targets, per-computer displays, membership and recovery records.** Leader Cuts and command keys run shell commands, so a rename lists any that mention the old name and never rewrites them.
- **The list is a Leader Cuts panel row.** Drag the divider to resize it, or fold it to a rail. This adds a first-panel fold to `PanelRow`, with its own stored width and fold.
- **No Edit as code button in the list header.** The `tiling.toml` notice on first run keeps a link to it.
- **The toolbar keeps the version and channel badge** and Nimble's own gear icon.
- **Events in two layers.** The two hooks Nimble already runs get a setup screen (#107). Actions when you switch to or leave a Workspace are #112, which also adds a line to the network rule in `AGENTS.md`.
- **Spacing like AeroSpace.** Separate gaps side by side and stacked, four outer edges, accordion offset and per-display overrides (#107). Splitting the inner gap is the only new setting.
- **Workspaces sits first in the toolbar**, before Benches. Nimble still opens on the last page used.
- **Rows show state, not windows.** A live window list is out of scope.
- **Direct previous and next stop at the ends** by default; one setting switches both to Wrap. Leader Cuts keep wrapping.
- **Keys follow the Workspace, not its position.** Reordering never retargets a key; a button renumbers digit keys to match the order.
- **After a display comes back**, the built-in display returns to its last active Workspace.
- **Pause releases keys.** As today, Workspace and window keys stop working while paused; hooks keep running.

## For implementers

- **Colour.** **A** (Auto) writes no colour, and the Workspace cycles the plate colours by position, as `desk_config.rs` does today. A swatch writes that plate's colour as `#rrggbb`; the app draws a known plate colour in the current theme's shade. A custom `#rrggbb` already in the file shows as an extra swatch with its value.
- **Rule names.** Use **Use Workspace layout**, **Float on its Workspace** and **Exclude from management** everywhere. Add rule offers only the last two, because Use Workspace layout is the same as no rule; changing an existing rule to it removes the rule.
- **Excluded label.** "Excluded · not positioned" in Benches, Capture, Arrange, Leader Rearrange and activity.
- **Workspace list.** A listbox: one Tab stop, ↑ ↓ to move, Enter to open, ⌥ ↑ and ⌥ ↓ to reorder. Focus order is on page 14.
- **Icons to add** to `src/nimble/src/app/icons.tsx`: `tiles`, `accordion`, `float`, `exclude`, `grip`, `reorder`, `unplug`, `wall` (stop at the end), `wrap`, `laptop`, `pause`, `arrow`, `bench` and `bring-back`. The mockups' `pencil`, `code`, `clock`, `right`, `chevback` and `down` are the existing `edit`, `cmd`, `history`, `chev`, `back` and a turned `chev`.
- **Windows and Linux.** No **Turn on** and no live state; everything else stays editable and is kept for your Mac. App rules still gate Bench placement there (#105). See page 11.

## Reading and editing the pages

- Pink numbered markers match the notes column on the right of each page.
- **Focused** is a filled dot, **active** a hollow square, and every status pairs its colour with a shape and a word.
- Examples are synthetic: HISENSE is the main display, the built-in display is the second, <kbd>⌥</kbd> and a digit switches, and <kbd>⌥</kbd> <kbd>⇧</kbd> and a digit sends and follows.
- Tokens, type and components match `src/nimble/src/App.css`. `nimble.css` copies those tokens and adds only what the mockups need.
- The pages are exported from the owner's design canvas. To change them, ask the owner to update the canvas, or edit the HTML here directly, changing the light and `.dark.html` copies together.
