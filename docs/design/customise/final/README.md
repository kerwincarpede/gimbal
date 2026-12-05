# Customise: final design

The design to build. It brings Workspaces, the Workspace bar and the focus highlight onto one page, built around one picture of your displays that you click to change. It starts from the [Opus study](../claude-opus-5.5/README.md), takes the left navigation from the [Gemini study](../gemini-4-neon/README.md) and the display map from the [Astra study](../gpt-6.2-astra/README.md), and applies two rounds of the owner's review.

Open [index.html](index.html) (or [index.dark.html](index.dark.html)) in a browser. It is one working page, not a set of static screens: select parts of the map, open the dialogs, drag the right pane's edge, and drag Workspace chips between displays. The bar above the app switches theme, scenario (**Two displays**, **Four displays**, **HISENSE unplugged**, **First run**, **Paused**), platform and window width. Notes under the app explain what you're looking at. Everything is a fixture; nothing reads your computer and nothing leaves the page. The page remembers the right pane's width and the folded list in `localStorage`, when the browser allows it.

## The idea

One **Workspaces** page. The centre is a diagram of the displays connected now, side by side in their arrangement and scaled to fit: each display's Workspace bar, sample windows laid out with that display's layout and gaps, the focus highlight on one of them, and under each display a shelf of its Workspaces. Displays that aren't connected sit in a row underneath, with their settings kept. Under the displays is the Workspace keys keyboard, as in Leader Cuts.

The diagram is for high-level areas, not every setting: the display, the bar and its parts, the highlighted window, and the layout (the other windows and the space between them). Selecting one shows its pane on the right: a line of guidance, then only the controls that area needs. Everything else is in a dialog, or in the **Behaviour** list on the left. Selecting something never switches Workspaces or moves windows.

## What changed after the review

### Round 1

| You asked | What the design does |
| --- | --- |
| Go with the Opus design | Opus's page, management strip, list, map with shelves, keys keyboard, Workspace pane and small dialogs are the base. |
| Left navigation with Workspaces, Appearance and Behaviour, as in Gemini | The list has **Workspaces** and **Behaviour** (Keys, Layout and spacing, App rules, Events). |
| Move the Workspace bar and focus highlight into the right column; no Appearance section | The bar and the highlighted window are parts of the map, and their settings open in the right pane. With nothing selected, the right pane keeps a switch for each under **On every display**. |
| Astra's map: one diagram you click to change each part, including the connected monitors | Monitors and laptops on a dotted stage, as Astra drew them, each part its own target. |
| The right pane is resizable and shows less | Drag its edge (300 to 560 points), use the arrow keys on the handle, or double-click to reset. Each pane opens with one line of guidance, then two to five short cards. |
| Keep the New Workspace dialog | Kept: one screen with the next free key filled in, and **Step by step…** for display then keys. |
| Remove **Every computer** and **Only this Mac** | Gone everywhere. A Workspace has one **Display** picker. |
| Simplify the keys step | One keyboard: pick a free number, and both keys follow from it. **No keys for now** skips them. |
| Remove the **Move Notes to HISENSE?** dialog | Dragging a chip to another display moves it at once, with **Undo** in the toast. |
| Remove the close-ups | Gone, with the **Map** and **Table** toggle. |

### Round 2

| You asked | What the design does |
| --- | --- |
| How do I get back to the Workspace bar after turning it off? | Its place stays on every display as a dashed **Workspace bar is off** strip. Select it to open the bar pane, whose switch turns it back on. The switch is also under **On every display** with nothing selected, and in each display's pane. |
| Remove the old shared display settings; they aren't used | Removed from the plan: a Workspace's display is a setting on this Mac only. Phase 2 deletes the shared `display` and the override split. |
| Use fake windows; it's just configuration | The map draws sample windows (three on a monitor, two on a laptop or a portrait display) to show the layout, the gaps and the focus highlight. It needs no window data. |
| Don't configure app rules from the map | Selecting a window no longer opens the app or a rule. The highlighted window opens the focus highlight; any other window, or the space between them, opens that display's layout. App rules stay in **Behaviour**. |
| Leave room for zones (BentoBox and FancyZones) | Layout now belongs to each display, with defaults in **Layout and spacing**. A display's layout can be **Tiles**, **Accordion** or **Zones**. Zones has templates (Priority, Columns, Grid) and an **Edit zones…** dialog, marked *later*. The map draws zone outlines. **Four displays** shows LG on zones. |
| What happens with three or four screens? | They sit side by side in their arrangement, screens aligned along the bottom, scaled to fit the centre (down to 42%, then the map scrolls sideways). Displays under 300 points wide get a compact bar: the front app's icon, the numbers, the clock and a **+n** for the rest. Under 170 points, only the numbers. Portrait displays stack their windows. |
| Remember the settings for connected monitors | Each display's settings belong to that display: its layout and gaps (or zones), its bar layout and readings, and the Workspaces that live on it. When it's unplugged, Nimble keeps them; its Workspaces wait on the main display; and it moves to a **Not connected · settings kept** row under the map. Select it to see what's kept and to **Forget** it. Plug it in and everything comes back. |

## Where things live

**Toolbar:** Workspaces · Benches · Leader Cuts. The Focus and Bar tabs go.

| Area | Holds |
| --- | --- |
| Management strip | Unchanged: the state, its reason (including displays that aren't connected), Pause or Resume or Turn on, and More (Turn off, Restore positions…, Bring all windows back, Show setup guide, Open tiling.toml). |
| List (left) | **Workspaces**, in order, with New and fold (drag or `⌥ ↑` `⌥ ↓` to reorder; **Setup n of 5** while the guide is unfinished). **Behaviour**: Keys, Layout and spacing (the defaults), App rules, Events. Folds to a rail of plates and icons. |
| Your desktop (centre) | The connected displays; the **Not connected** row when there are remembered displays; the Workspace keys keyboard (**Switch** or **Send and follow**). A hover label names each part. |
| Right pane | The selection's pane. Resizable. Under 860 points wide it opens over the map as a sheet with a close button. |

### What each part of the map opens

| Select | Right pane | Inline | In a dialog |
| --- | --- | --- | --- |
| Nothing (or Esc) | **Your desktop** | What you can select; Workspace bar and Focus highlight switches; New Workspace; Use suggested keys… | — |
| A Workspace chip, list row or key | **The Workspace** | Switch to (with its reason when disabled), More, Display, Colour, Keys (select to record), When you switch to, When you leave | Rename, Remove, Add an action |
| A display's bezel or name | **The display** | Its Workspaces (+ New here), its layout, its bar layout (or the bar switch while the bar is off) | Readings… |
| A display in the Not connected row | **The display, not connected** | What Nimble kept for it, the Workspaces waiting for it | Forget… |
| The bar, or its dashed strip while it's off | **Workspace bar** | On or off, look, theme, Duplicate, More (New look…, Rename…, Delete), this display's bar layout | Edit look… (six tabs, live preview), Readings…, New look |
| The Workspace numbers | **Workspace numbers** | Current, Position, Notch | Edit look… for slot size, flare and camera gap |
| A reading (front app, AI usage, CPU, memory, battery, volume, clock), or **+n** | **The reading** (or the bar) | Show on this display, move left or right; for AI usage, providers and how often to check | Readings… |
| The highlighted window | **Focus highlight** | On or off, style, colour | Customise… (width, corners, placement, opacity, dim others, motion), When it shows… |
| Any other window, or the space between windows | **Layout on that display** | Tiles, Accordion or Zones; zone template; own gaps; between and around (the map retiles as you drag) | Edit zones… (later) |
| Layout and spacing, in the list | **The defaults** | Layout, gaps, Animate retiling, the displays with their own | Animation (duration, easing) |
| Keys, in the list | **Keys** | Match digit keys to the order; the keyboard gets an outline | Use suggested keys…, Clear…, All keys… |
| App rules, in the list | **App rules** | The rules | Add an app rule |
| Events, in the list | **Events** | The two commands and their last result | — |

## States in the prototype

- **First run.** No Workspaces, management off, the bar off (its dashed strip shows), loose sample windows, and the five-step guide in the right pane: make a Workspace, give it keys, choose its display, show the bar, pick a focus highlight. Each step changes the picture. **Not now** hides it; More → **Show setup guide** brings it back.
- **Four displays.** DELL (portrait, accordion, compact bar), HISENSE (main), Built-in (notch) and LG (zones), with Design on DELL and Docs on LG.
- **Two displays.** DELL and LG are remembered: they sit in the **Not connected** row with the dates they were last connected.
- **HISENSE unplugged.** Only Built-in is drawn. HISENSE joins the Not connected row with "5 Workspaces wait", its Workspaces show **Waiting** in the list and on Built-in's shelf, and the strip says why.
- **Paused.** The strip shows Resume, and the focus highlight turns dashed.
- **Windows and Linux.** No bar and no Workspace keys; the strip says window management is available on macOS. On Linux the focus pane explains Wayland and offers the compositor snippet.
- **Narrow.** The list folds to a rail, the map shrinks to fit, and the right pane opens over the map.

## Coverage

The [Opus coverage table](../claude-opus-5.5/README.md#coverage) still lists every control, state and message on today's three pages. This design keeps those homes except for these changes:

| Today, or in the Opus study | Now |
| --- | --- |
| Focus tab; Bar tab (macOS) | The highlighted window and the bar on the map. A saved Focus or Bar view opens Workspaces with that part selected; the bar's request to open its settings selects the bar. |
| List groups On screen (Workspace bar, Focus highlight, Displays) and How windows behave | One group, **Behaviour**. The bar, the focus highlight and each display are selected on the map. |
| Preferred display, On this Mac, Clear this display override, "Shared with your other computers" | One **Display** picker, saved on this Mac. Remembered displays are listed as "Not connected". |
| Move dialog after a drag (every computer or only this Mac) | Removed: the drag moves the Workspace, with Undo. |
| New Workspace: Preferred display; Only this Mac on the display step; keys step with four keyboards, Record other keys and No keys | **Display**; display cards; one keyboard of free numbers and **No keys for now**. |
| Close-ups (keys, bar at real size, focused window, gaps, app rules on screen, what runs when you switch) | Removed. The keys keyboard stays under the map; the run order is one line in the Workspace pane. |
| Map and Table toggle; the assignments table | Removed. Each display's pane lists its Workspaces. |
| The real windows of each Workspace on the map | Sample windows. |
| Workspace Links card | One line at the end of the Workspace pane. |
| Bar look editor as a wide inspector | **Edit look…** dialog with a live preview. |
| Layout (Tiles or Accordion) for every display; gaps per display | Defaults in **Layout and spacing**; each display can have its own layout and gaps, and later zones. |
| Spacing and Layout and animation as two entries | One, **Layout and spacing**. Animation details are in a dialog. |
| A display that isn't connected | Its settings are kept; it's listed under the map and in Display pickers; **Forget…** deletes what was kept. |
| Readings per display, under the bar | Each reading on the map, plus **Readings…** for the ones not shown. |

## Implementation plan

Every merge to `main` ships, so each phase leaves Nimble complete: the Focus and Bar tabs go only in the phase that gives their settings a home on the map. The phases can land as one PR or as one PR each.

### Phase 1: the page, the map and the right pane

- `live-workspaces/WorkspacesPage.tsx` becomes the three-area page: the list on the left, the diagram in the centre, and the right pane in `leader/PanelRow.tsx`'s `inspector` panel, with its minimum raised to 300 and a maximum of 560, so it resizes, remembers its width and folds the same way as in Leader Cuts.
- New `live-workspaces/map/`:
  - `DesktopMap.tsx` places `status.displays` side by side in the order of their frames, aligned along the bottom, and scales them to fit the centre, down to 42%, then scrolls sideways. Portrait displays are drawn upright.
  - `SampleWindows.tsx` draws sample windows from the display's layout and gaps (`layout.ts` computes the rectangles for Tiles, Accordion and, later, zones). No window data is read.
  - `MapBar.tsx` draws each display's bar from the bar state and preset, in three sizes (full, compact under 300 points, numbers only under 170), and the dashed strip while the bar is off.
  - `KeysStrip.tsx` reuses the Leader Cuts keycap styles.
  - Each part is a button with an accessible name and the hover label.
- New `selection.ts`: one `Selection` union (desktop, workspace, display, bar, bar part, focus, layout with an optional display, keys, rules, events, guide), kept across reloads like the last view.
- The right pane's panes reuse today's components: `WorkspaceInspector.tsx` (shortened), `KeysSetup.tsx`, `LayoutSetup.tsx` with `SpacingSetup.tsx`, `AppRules.tsx`, `EventsSetup.tsx`. A shared `PaneHeader` gives each pane its header and guidance line.
- The list keeps its rows and reordering; the Setup entries become the **Behaviour** group.
- Tests: selection from each map part, keyboard reach and names of every part, two to four displays and their scales, portrait and compact bars, pane resizing limits, the guidance lines.

### Phase 2: one display per Workspace, on this Mac

- Remove the shared `display` from `tiling.toml`'s Workspaces and from `NamedWorkspace` (`live-workspaces/api.ts`), with the Rust reader and editor (`manager/editor.rs`, `runtime/config.rs`). A Workspace's display lives only in this Mac's local store, where `computerDisplay` lives today, renamed `display`. When it's empty or the display isn't connected, the Workspace uses the main display.
- `WorkspaceInspector.tsx` shows one **Display** picker; **Preferred display**, **On this Mac**, **Clear this display override** and the override row in Links go. `WorkspaceDialog.tsx` asks for **Display**.
- Drag a chip to another shelf to set the display, with an undoable toast.
- Tests: the picker, the drag, undo, a display that isn't connected, and a `tiling.toml` that still has `display` (ignored, and dropped the next time Nimble writes the file).

### Phase 3: displays Nimble remembers

- Per-display settings are keyed by the display's stable ID and kept when it's unplugged: layout and gaps in `tiling.toml`'s `displays` rules (`DisplayRule` in `live-workspaces/tiling.ts`, which already holds gaps by `id` or `name`), bar layout and readings in the bar's display settings (`BarDisplay` in `bar/api.ts`), and Workspace displays in the local store. Nimble records when each display was last connected.
- `DisplayRule` gains `layout` (`tiles`, `accordion`, and later `zones`), so layout can differ per display; the top-level `layout` stays the default.
- The map's **Not connected · settings kept** row and its pane; **Forget…** deletes the display's rule, bar settings and last-connected date, and moves its Workspaces to the main display.
- Tests: unplug and replug restores everything; Forget; a display renamed by the system still matches by ID.

### Phase 4: New Workspace

- One screen as today plus the keys row with the next free number; **Step by step…** adds the display cards and the one-keyboard keys step. Opened from New, a free key, or the + on a shelf, which fills in that key or display.
- Tests: name errors, the next free key, no keys, each opener's prefill, Esc and Cancel never create anything.

### Phase 5: the bar on the map (macOS)

- The bar, the Workspace numbers and each reading are parts of the map. The bar pane, the numbers pane and the reading panes take their controls from `bar/BarSettingsSection.tsx` and `bar/widgets.ts`; AI usage keeps its providers and interval with the reading.
- `BarPresetEditor.tsx` moves into the **Edit look…** dialog with a live preview; Default stays read-only with "Duplicate it to change it."
- The Bar tab goes, and `BarPage.tsx` is removed. The bar's request to open its settings, and a saved Bar view, open Workspaces with the bar selected.
- No new network requests: AI usage checks keep the rule in `AGENTS.md`.
- Tests: each part's pane, the bar-off strip, look duplicate, rename and delete, hiding and moving a reading, the redirect.

### Phase 6: the focus highlight on the map

- The highlighted window opens the focus pane: switch, style tiles and colour inline; `FocusPage.tsx`'s Customise and When it shows tabs move to a dialog; the Wayland snippet stays in the pane on Linux.
- The Focus tab goes, and a saved Focus view opens Workspaces with the highlighted window selected.
- Tests: every style and colour choice, the dialog, Wayland, Windows and X11.

### Phase 7: first run, states and platforms

- The setup guide in the right pane on first run, **Setup n of 5** in the list, More → **Show setup guide**.
- The paused highlight; the narrow window sheet under 860 points; Windows and Linux without the bar and keys.
- Update the README and the docs site where they describe the Focus and Bar pages, and the screenshots.

### Room for zones, later

The zones work (BentoBox and FancyZones) plugs into what Phases 1 and 3 build: a third layout value on `DisplayRule`, zone rectangles from `layout.ts` for the sample windows, the **Zones** card in the display's layout pane, and **Edit zones…** as a full-size editor dialog for one display. Until then, Zones isn't offered.

## Open questions

1. **Last-connected date.** Nimble doesn't record when a display was last connected today. Should it, so the Not connected row can say "Last connected 2 Dec", or is the display's name enough?
2. **Forgetting automatically.** Should Nimble forget a display it hasn't seen for a long time (for example 90 days), or only when you choose **Forget…**?
