# Customise: Workspaces, Bar and Focus as one desktop

A static design study unifying Nimble's **Workspaces**, **Focus** and **Bar** pages into one desktop-customisation experience, while keeping **Benches** and **Leader Cuts** unchanged except where they connect.

Open [index.html](index.html) in a browser to start, or [index.dark.html](index.dark.html) for the dark theme. Every page links to the index, to its previous and next page, and to its other theme. All fixtures are local, with no network requests or external scripts.

## The problem

Today Nimble shows five top-level toolbar tabs on macOS (**Workspaces**, **Benches**, **Leader Cuts**, **Focus**, **Bar**) and four on Windows and Linux. Three of them configure the same live desktop, yet never refer to each other:

- **Workspaces** splits into a list and six Setup sub-pages (`Displays`, `Layout and animation`, `Keys`, `App rules`, `Spacing`, `Events`) with no live picture of your displays on the main view and a three-line empty state.
- **Focus** sits in its own tab despite reacting directly to Workspaces (Workspace colour plate, dashed highlight while paused) and Leader Cuts (amber highlight while a leader menu is open).
- **Bar** opens on a long single-column list of 46 preset fields (all disabled while read-only **Default** is selected), per-display widgets and AI usage settings, with no live preview of the bar.

**Leader Cuts** feels immediately intuitive because it puts a direct-manipulation picture (the keyboard) beside an inspector, pairs it with a resizable and foldable rail (`PanelRow`), uses dialogs for setup and safety, and gives new users starting points.

## The idea

Merge **Workspaces**, **Bar** and **Focus** into one **Workspaces** hub, reducing the toolbar to Nimble's three core nouns (**Workspaces**, **Benches**, **Leader Cuts**). Every screen inside Workspaces shares a three-column layout borrowed from Leader Cuts: a foldable rail on the left (Workspaces, Appearance, Behaviour), a persistent **Live Desktop Map** with a contextual **lens** in the centre, and the full **inspector** beside it on the right. Clicking a Workspace plate, a bar reading, the highlighted window or a key updates the inspector beside the map without moving real windows. Everyday controls stay inline; guided creation, rare or widget-specific settings (such as AI usage) and destructive confirmations use dialogs where **Cancel** and `Esc` never apply the draft. First run opens directly on the empty desktop with accurate zero counts and an inline five-step checklist beside the user's own displays, updating the map as each step completes.

## Information architecture

**Toolbar:** **Workspaces**, **Benches**, **Leader Cuts**. Focus and Bar move into **Workspaces** under **Appearance**. Nimble still opens on the last view used; a saved Focus or Bar view opens Workspaces with that section selected, and the bar's `bar://open-bar-page` event opens Workspaces with **Workspace bar** selected.

**Why merge instead of keeping three tabs or nesting sub-tabs.** Workspaces, the Workspace bar and the Focus highlight all act on the same display and windows. Keeping the desktop map visible in the centre column across every view lets users see directly how a Workspace's number fills a bar slot, how its colour marks a focus ring, and how the bar reserves space above tiled window gaps. Merging also keeps the toolbar identical on Windows and Linux, where **Workspace bar** is simply omitted from **Appearance**.

**Three-column studio (reflows cleanly at 1040 pt and 860 pt):**

| Area | Holds |
| --- | --- |
| Management strip | All ten live ownership states, primary safe action, shortcut and key-action warnings, and **More** (**Turn off**, **Restore positions…**, **Bring all windows back**, **Setup guide…**). |
| Left rail (`PanelRow`) | **Workspaces** (`New`, optional **Setup n of 5** chip, ordered list with plates, status shapes and switch keycaps), **Appearance** (**Workspace bar** on macOS only, **Focus highlight**, each with a live status dot and active preset), and **Behaviour** (**Keys**, **Layout and spacing**, **App rules**, **Events**). |
| Centre column | Persistent **Live Desktop Map** (with **Visual map** and **Assignment table** toggle) above a contextual lens: four-view **Keys lens** on Workspaces and Keys, clickable real-size **Bar close-up** on Bar, **Window close-up** with signal simulator on Focus, measured **Spacing preview** on Layout and spacing, **Overlay app** and legend on App rules, and **What runs when you switch** timeline on Events. |
| Right column | Full inspector beside the map: complete Workspace detail (Display, Colour with bar and focus previews, When you switch to, When you leave, Keys and links), Bar display layouts and widgets, Focus Presets/Customise/When it shows, or the active Behaviour screen. |

## Pages

| # | Light | Dark | Shows |
| --- | --- | --- | --- |
| Index | [index.html](index.html) | [index.dark.html](index.dark.html) | Information architecture, glossary, dialog rule and screen gallery |
| 01 | [first-run.html](first-run.html) | [first-run.dark.html](first-run.dark.html) | Empty desktop, accurate fresh-install rail counts, starter templates, live five-step checklist and upgrade notice |
| 02 | [workspaces.html](workspaces.html) | [workspaces.dark.html](workspaces.dark.html) | Persistent desktop map (Visual map and Assignment table), Keys lens and complete side-by-side Workspace inspector |
| 03 | [bar.html](bar.html) | [bar.dark.html](bar.dark.html) | Persistent desktop map, clickable real-size bar close-up, per-display layout, all 8 widgets and preset controls |
| 04 | [bar-presets.html](bar-presets.html) | [bar-presets.dark.html](bar-presets.dark.html) | Read-only Default specimen and all six source preset sections expanded with all 46 controls drawn individually |
| 05 | [focus.html](focus.html) | [focus.dark.html](focus.dark.html) | Persistent desktop map, window close-up with desktop signal simulator, Presets, Customise and When it shows |
| 06 | [keys.html](keys.html) | [keys.dark.html](keys.dark.html) | Four-view keyboard lens, all 7 Workspaces, Step controls, 12-cell Windows grid and all 13 single commands |
| 07 | [layout-spacing.html](layout-spacing.html) | [layout-spacing.dark.html](layout-spacing.dark.html) | Merged Layout, Animation (Ease out, Ease in-out, Linear), Floating windows, Spacing and per-display overrides |
| 08 | [app-rules.html](app-rules.html) | [app-rules.dark.html](app-rules.dark.html) | Overlay app card, search/filter, pending exclusion releases, expanded inline rule editor and unmatched warning |
| 09 | [events.html](events.html) | [events.dark.html](events.dark.html) | Switch timeline strip, both hooks with all four NIMBLE variables, Not run yet, Ran, Failed and Workspace action links |
| 10 | [dialogs.html](dialogs.html) | [dialogs.dark.html](dialogs.dark.html) | Guided creation and setup dialogs: New Workspace, Add action, Display assignment, New bar preset, AI usage, Add rule |
| 11 | [confirmations.html](confirmations.html) | [confirmations.dark.html](confirmations.dark.html) | All 13 small dialogs, confirmations and error states side by side with anchors |
| 12 | [disconnected.html](disconnected.html) | [disconnected.dark.html](disconnected.dark.html) | HISENSE unplugged ghost monitor, waiting Workspaces, fallback explanation and no-displays message |
| 13 | [states.html](states.html) | [states.dark.html](states.dark.html) | Six desktop map states, all ten Management Strip states, key warnings, loading, load errors and all four save lines |
| 14 | [narrow.html](narrow.html) | [narrow.dark.html](narrow.dark.html) | Compact drill-down under 860 pt, keyboard focus order badges and non-colour status cues |
| 15 | [platforms.html](platforms.html) | [platforms.dark.html](platforms.dark.html) | Windows, Linux Wayland (Hyprland snippet, Copied and failure), Linux X11 (uncomposited) and parity table |

---

## Coverage table (one control or state per row)

Every control, state, error message, disabled reason and platform fallback in `src/nimble/src/live-workspaces/`, `src/nimble/src/focus/` and `src/nimble/src/bar/` is listed individually below. **Existing** keeps the same control and wording; **changed** moves or reshapes it while keeping its capability; **new** is introduced by this study.

### 1. Toolbar, loading, notices and save status

| Current control, state or message | New home | Status |
| --- | --- | --- |
| Toolbar **Workspaces** tab | Toolbar tab 1 ([workspaces.html](workspaces.html)) | existing |
| Toolbar **Focus** tab | Workspaces › Appearance › **Focus highlight** ([focus.html](focus.html)) | changed |
| Toolbar **Bar** tab (macOS only) | Workspaces › Appearance › **Workspace bar** ([bar.html](bar.html)) | changed |
| `bar://open-bar-page` and `bar://open-workspaces` events | Opens Workspaces with Bar or Workspaces selected ([bar.html](bar.html)) | changed |
| `openAppRules` from Bench Arrange warning | Opens Workspaces › Behaviour › **App rules** ([app-rules.html](app-rules.html)) | existing |
| Loading state: `Loading Workspaces…` | Above map ([states.html#file-states](states.html#file-states)) | existing |
| Load failure with **Reload** and **Open tiling.toml** | Above map ([states.html#file-states](states.html#file-states)) | existing |
| `snapshot.problem` and save failure notice | Above map ([states.html#file-states](states.html#file-states)) | existing |
| Dismissible `snapshot.notice` warning | Above map ([first-run.html](first-run.html)) | existing |
| Upgrade info notice (`Open tiling.toml`, `Dismiss`) | Above map; starts checklist at step 4 ([first-run.html](first-run.html)) | changed |
| Upgrade write error (`Try again`, `Open tiling.toml`) | Above map ([states.html#file-states](states.html#file-states)) | existing |
| Save line: `Changes save as you go.` | Inspector header ([states.html#save-states](states.html#save-states)) | existing |
| Save line: `Saving…` | Inspector header ([states.html#save-states](states.html#save-states)) | existing |
| Save line: `Changes not saved.` | Inspector header ([states.html#save-states](states.html#save-states)) | existing |
| Save line: `Saving unavailable.` | Inspector header ([states.html#save-states](states.html#save-states)) | existing |
| Live toasts and screen-reader announcements | Unchanged across saves, reorders and actions ([workspaces.html](workspaces.html)) | existing |

### 2. Management strip and map states

| Current control, state or message | New home | Status |
| --- | --- | --- |
| `Managing windows` (display and tiled count, isolated hidden count, empty 1-group note, fallback reason) | Management strip ([states.html#strip-managing](states.html#strip-managing)) | existing |
| `Window management is off` (`Turn on`, busy reason, empty 1-group note) | Management strip ([states.html#strip-off](states.html#strip-off)) | existing |
| `Paused` (`Resume`, keys released and events keep running note) | Management strip and dashed map ring ([states.html#strip-paused](states.html#strip-paused)) | existing |
| `Needs Accessibility access` (`Open permissions`, disabled `Turn on`) | Management strip ([states.html#strip-perm](states.html#strip-perm)) | existing |
| `<Manager> is managing windows` (`Check again`) | Management strip ([states.html#strip-conflict](states.html#strip-conflict)) | existing |
| `A Bench is placing windows` (`Tiling waits until it finishes.`) | Management strip ([states.html#strip-bench](states.html#strip-bench)) | existing |
| `tiling.toml has a problem` (`Open tiling.toml`, last working settings) | Management strip ([states.html#strip-toml](states.html#strip-toml)) | existing |
| `Waiting for windows to come back` (`Bring all windows back`) | Management strip ([states.html#strip-recovery](states.html#strip-recovery)) | existing |
| `Some windows couldn't come back` (`Bring all windows back`) | Management strip ([states.html#strip-some-back](states.html#strip-some-back)) | existing |
| `Window management is available on macOS` (Windows and Linux) | Management strip ([states.html#strip-unsupported](states.html#strip-unsupported)) | existing |
| `Pause` and `Resume` buttons | Management strip ([states.html#strip-managing](states.html#strip-managing)) | existing |
| `More` › `Turn off` | Management strip › More ([workspaces.html](workspaces.html)) | existing |
| `More` › `Restore positions…` (confirmation dialog) | Confirmation dialog ([confirmations.html#restore](confirmations.html#restore)) | existing |
| `More` › `Bring all windows back` | Management strip › More ([workspaces.html](workspaces.html)) | existing |
| `More` › `Setup guide…` | Management strip › More ([first-run.html](first-run.html)) | new |
| `Another app holds some keys. Nimble's other keys still work.` + `Keys` | Under strip ([states.html#strip-keys](states.html#strip-keys)) | existing |
| `Nimble's keys are off until this is fixed.` + `Keys` | Under strip ([states.html#strip-keys](states.html#strip-keys)) | existing |
| `Key action failed.` alert | Under strip ([states.html#strip-keys](states.html#strip-keys)) | existing |
| Map state: Off (loose overlapping windows, no bar space) | Desktop map ([states.html#map-off](states.html#map-off)) | new |
| Map state: Paused (dashed focus highlight) | Desktop map ([states.html#map-paused](states.html#map-paused)) | new |
| Map state: Leader menu open (amber focus highlight) | Desktop map ([states.html#map-leader](states.html#map-leader)) | new |
| Map state: Managing with 0 Workspaces | Desktop map ([states.html#map-zero](states.html#map-zero)) | new |
| Map state: Bar and Focus off | Desktop map ([states.html#map-nobar](states.html#map-nobar)) | new |
| Map state: Accordion layout | Desktop map ([states.html#map-accordion](states.html#map-accordion)) | new |

### 3. First run, Workspace rail and Desktop Map

| Current control, state or message | New home | Status |
| --- | --- | --- |
| Empty state (`No Workspaces yet`, `Changes save to tiling.toml…`, `Open tiling.toml`) | Empty desktop beside live checklist ([first-run.html](first-run.html)) | changed |
| Starter templates (Developer, Two displays) and live 5-step checklist | First run inspector ([first-run.html](first-run.html)) | new |
| Returning-user `Setup n of 5` chip | Rail sub-header ([first-run.html](first-run.html), [workspaces.html](workspaces.html)) | new |
| Rail header: `Workspaces`, `New` button, fold button, `PanelRow` resizer | Left rail ([workspaces.html](workspaces.html)) | existing |
| Workspace rows: plate, name, `● Focused`, `□ Active`, `↪ Waiting`, switch keycap | Left rail ([workspaces.html](workspaces.html), [disconnected.html](disconnected.html)) | existing |
| Listbox keyboard nav (`↑`, `↓`, `Enter`), drag and `⌥ ↑`/`⌥ ↓` (`Alt+↑`/`↓`) reorder + hint | Left rail ([workspaces.html](workspaces.html), [narrow.html](narrow.html)) | existing |
| `+ Add a Workspace` empty-rail button | Left rail ([first-run.html](first-run.html)) | existing |
| Setup › `Displays` cards and assignment table | Persistent **Live Desktop Map** with **Visual map** and **Assignment table** toggle ([workspaces.html](workspaces.html)) | changed |
| Explicit inspect rule: `Selecting a Workspace here does not switch to it.` | Desktop map sub-header ([workspaces.html](workspaces.html)) | new |
| Disconnected display ghost card and fallback pills | Desktop map ([disconnected.html](disconnected.html)) | new |
| `No connected displays were reported.` | Disconnected and Layout and spacing ([disconnected.html#no-displays](disconnected.html#no-displays)) | existing |

### 4. Workspace inspector and Workspace dialogs

| Current control, state or message | New home | Status |
| --- | --- | --- |
| Large plate, clickable Rename title button, `Workspace n of N · Focused/Active` | Workspace inspector header ([workspaces.html](workspaces.html)) | existing |
| `Switch to` button and all disabled reasons (focused, paused, recovery pending, saving, broken file) | Workspace inspector header ([workspaces.html](workspaces.html)) | existing |
| `More` menu: `Rename`, `Move up`, `Move down`, `Remove…` | Workspace inspector header ([workspaces.html](workspaces.html)) | existing |
| `Preferred display` select (`Main display`, `· Not connected`) + `Shared with your other computers` | Display card ([workspaces.html#ws-display](workspaces.html#ws-display), [disconnected.html](disconnected.html)) | existing |
| `On this Mac` (or computer) override select (`Same as preferred`) | Display card and Display assignment dialog ([workspaces.html#ws-display](workspaces.html#ws-display), [dialogs.html#assign-display](dialogs.html#assign-display)) | changed |
| `Clear this display override` button | Display card and Display assignment dialog ([workspaces.html#ws-display](workspaces.html#ws-display), [dialogs.html#assign-display](dialogs.html#assign-display)) | existing |
| `Showing on` / `Display when selected` + disconnected fallback message | Display card ([workspaces.html#ws-display](workspaces.html#ws-display), [disconnected.html](disconnected.html)) | existing |
| Colour picker: `A` (Auto), 6 plate swatches (Blue, Teal, Green, Amber, Red, Purple) | Colour card ([workspaces.html#ws-colour](workspaces.html#ws-colour)) | existing |
| Existing custom `#rrggbb` colour swatch preserved with its value | Colour card ([workspaces.html#ws-colour](workspaces.html#ws-colour)) | existing |
| Live preview of Workspace colour in bar slot and on focus ring | Colour card ([workspaces.html#ws-colour](workspaces.html#ws-colour)) | new |
| `When you switch to <name>` and `When you leave <name>` lists, drag/`⌥ ↑`/`↓` reorder, run results (`✓ Ran`, `Failed`), remove, execution order note | Workspace inspector ([workspaces.html#ws-actions](workspaces.html#ws-actions)) | existing |
| Add action: `Run a command` (`sh -c`, 60 s limit), `Switch to a Bench` (`Make a Bench first` disabled state), `Open an app` (Mac AppPicker / text elsewhere), `Open a URL` (http/https/mailto) | Guided **Add action** dialog ([dialogs.html#add-action](dialogs.html#add-action)) | changed |
| `Workspace actions run on macOS.` non-macOS note | Add action dialog and Windows view ([dialogs.html#add-action](dialogs.html#add-action), [platforms.html#windows](platforms.html#windows)) | existing |
| `Keys and links`: Direct/Service keys, linked Benches (landing and placements), per-Mac override, shell commands (`Edit by hand`), `No keys or links yet` | Workspace inspector ([workspaces.html#ws-links](workspaces.html#ws-links)) | existing |
| `New Workspace` dialog: Name, Colour, Preferred display, Place it, plus optional pre-filled Switch key | Creation dialog ([dialogs.html#new-workspace](dialogs.html#new-workspace)) | changed |
| `New Workspace` name errors (case-insensitive duplicate, control characters) | Confirmations gallery ([confirmations.html#name-error](confirmations.html#name-error)) | existing |
| `Rename Workspace` step 1 (Name) and step 2 (impact list + shell command warning) | Confirmations gallery ([confirmations.html#rename-1](confirmations.html#rename-1), [confirmations.html#rename-2](confirmations.html#rename-2)) | existing |
| `Remove Workspace` (destination select, parked recovery steps) and last-Workspace wording | Confirmations gallery ([confirmations.html#remove](confirmations.html#remove), [confirmations.html#remove-last](confirmations.html#remove-last)) | existing |
| Stale-save dialog error with `Reload` and disabled submit | Confirmations gallery ([confirmations.html#stale-file](confirmations.html#stale-file)) | existing |

### 5. Behaviour: Keys (`keys.html`, `confirmations.html`)

| Current control, state or message | New home | Status |
| --- | --- | --- |
| Four-view Keyboard lens (**Switch**, **Send and follow**, **Step**, **Windows**) | Under Desktop Map ([workspaces.html](workspaces.html), [keys.html](keys.html)) | new |
| Platform note (`These work anywhere…` vs `Saved here and used on your Mac…`) | Keys header and centre card ([keys.html](keys.html)) | existing |
| `Use the suggested keys…` dialog (Workspaces and Windows plans, skipped reasons) | Confirmation dialog ([confirmations.html#suggested-keys](confirmations.html#suggested-keys)) | existing |
| `Match digit keys to the order` button and skipped card | Keys header ([keys.html](keys.html)) | existing |
| `Clear Workspace keys` (count + window keys stay) | Promoted to confirmation dialog ([confirmations.html#clear-keys](confirmations.html#clear-keys)) | changed |
| Workspace keys table: all 7 Workspaces, `Switch to it`, `Send window and follow` | Keys inspector ([keys.html#workspace-keys](keys.html#workspace-keys)) | existing |
| Key recorder (`Press keys…`, `Esc` cancels, `Backspace` clears, 14 s timeout, `also` multi-chord) | Keys inspector ([keys.html#workspace-keys](keys.html#workspace-keys)) | existing |
| Inline clash resolution (`Use it here` / `Keep <old>`), reserved key lock, `Another app holds this key` | Keys centre and table ([keys.html](keys.html)) | existing |
| Empty Workspaces note: `Add a Workspace to give it keys.` | Keys centre card ([keys.html](keys.html)) | existing |
| `Step through Workspaces`: `Previous`, `Next`, `Back` (`Last Workspace you were on`) | Keys inspector ([keys.html#step-keys](keys.html#step-keys)) | existing |
| `At the ends`: `Stop` / `Wrap around` segmented control, disabled/mixed states, Leader Cuts note | Keys inspector ([keys.html#step-keys](keys.html#step-keys)) | existing |
| Windows direction grid: `Focus` (Left, Down, Up, Right) | Keys inspector ([keys.html#window-grid](keys.html#window-grid)) | existing |
| Windows direction grid: `Move` (Left, Down, Up, Right) | Keys inspector ([keys.html#window-grid](keys.html#window-grid)) | existing |
| Windows direction grid: `Join` (Left, Down, Up, Right) | Keys inspector ([keys.html#window-grid](keys.html#window-grid)) | existing |
| Window command: `Previous window` (`In layout order`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Next window` (`In layout order`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Shrink` (`By 50 points`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Grow` (`By 50 points`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Even out sizes` | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Tiles or Accordion` (`For the focused window's group`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Float or tile` (`Takes it out of the layout, or puts it back`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Fill the display` (`Inside the edge gaps; press again to go back`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Flatten the layout` (`Puts every window back in one row`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Window command: `Close other windows` | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Bar command: `Focus the Workspace bar` (`Arrows move, Return switches, Esc leaves`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| Display command: `Keep the display awake` (`Press again to let the display sleep`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |
| App command: `Show or hide Nimble` (`Built in on macOS, and works with management off`) | Keys inspector ([keys.html#window-single](keys.html#window-single)) | existing |

### 6. Behaviour: Layout and spacing (`layout-spacing.html`)

| Current control, state or message | New home | Status |
| --- | --- | --- |
| `Layout` choice cards (`Tiles`, `Accordion`) + `toggle-layout` key hint | Merged into Layout and spacing ([layout-spacing.html#layout](layout-spacing.html#layout)) | changed |
| `Animate retiling` switch + non-blocking / no-switch-animation explanation | Layout and spacing ([layout-spacing.html#animation](layout-spacing.html#animation)) | existing |
| Animation `Duration` (`0` to `500 ms`) | Layout and spacing ([layout-spacing.html#animation](layout-spacing.html#animation)) | existing |
| Animation `Easing`: `Ease out`, `Ease in-out`, `Linear` + Reduce motion note | Layout and spacing ([layout-spacing.html#animation](layout-spacing.html#animation)) | existing |
| `Floating windows` card (`toggle-float` key hint, `Floats · N` link to App rules, overlay note) | Layout and spacing ([layout-spacing.html#floating](layout-spacing.html#floating)) | existing |
| `Spacing preview` display selector + SVG preview with Workspace bar space reserved | Centre lens under map ([layout-spacing.html](layout-spacing.html)) | changed |
| `Between windows`: `Same both ways` switch, `Side by side`, `Stacked` (in points) | Layout and spacing ([layout-spacing.html#gaps](layout-spacing.html#gaps)) | existing |
| `Around the edge`: `Same on every side` switch, `Top`, `Bottom`, `Left`, `Right` around Screen box | Layout and spacing ([layout-spacing.html#gaps](layout-spacing.html#gaps)) | existing |
| `Accordion offset` (in points) | Layout and spacing ([layout-spacing.html#gaps](layout-spacing.html#gaps)) | existing |
| `Each display`: per-display `Own spacing` switch + 6 optional fields (grey shared placeholder) | Layout and spacing ([layout-spacing.html#per-display](layout-spacing.html#per-display)) | existing |
| Disconnected display spacing rule (`Not connected · kept for when it is` + `Remove`) | Layout and spacing ([layout-spacing.html#per-display](layout-spacing.html#per-display)) | existing |

### 7. Behaviour: App rules and Events (`app-rules.html`, `events.html`, `dialogs.html`)

| Current control, state or message | New home | Status |
| --- | --- | --- |
| `Overlay app` card (`<App> follows focus`, `Change app`, `Turn off`, `No overlay app`, `Choose app`) | Centre lens on App rules ([app-rules.html#overlay](app-rules.html#overlay)) | changed |
| `A rule in tiling.toml matches nothing` notice + `Open tiling.toml` | App rules inspector ([app-rules.html](app-rules.html)) | existing |
| `Filter rules` search + `All / Floats / Excluded` segmented filter + `No rules match` / `Clear filter` | App rules inspector ([app-rules.html](app-rules.html)) | existing |
| Pending exclusion release: `Releasing` working banner | App rules inspector ([app-rules.html#pending-releases](app-rules.html#pending-releases)) | existing |
| Pending exclusion release: `Not released yet` blocked alert (`Try again`, `Bring all windows back`) | App rules inspector ([app-rules.html#pending-releases](app-rules.html#pending-releases)) | existing |
| Inline Rule Editor: `Use Workspace layout` (removes rule), `Float on its Workspace`, `Exclude from management`, `Save`/`Cancel` | App rules inspector ([app-rules.html#rule-editor](app-rules.html#rule-editor)) | existing |
| Rule IDs list with per-ID `Remove` and `Add another ID` | App rules inspector ([app-rules.html#rule-editor](app-rules.html#rule-editor)) | existing |
| Platform match footer, other-computer rules count, 3-rule legend | App rules lens and footer ([app-rules.html](app-rules.html)) | existing |
| `Add rule` 2-step dialog (Last-used app, Installed search, Manual ID → Float vs Exclude + 6-row `What each rule means` table) | Dialogs page ([dialogs.html#add-rule](dialogs.html#add-rule)) | existing |
| `What runs when you switch` timeline strip | Centre lens on Events ([events.html](events.html)) | new |
| Hook 1: `When the focused Workspace changes` (Command textarea, `Clear`, `Run now`, `Ran …`) | Events inspector ([events.html#hooks](events.html#hooks)) | existing |
| Hook 2: `When another window takes focus` (Command textarea, `Clear`, `Run now`, `Failed` + stderr) | Events inspector ([events.html#hooks](events.html#hooks)) | existing |
| All four hook variable chips: `$NIMBLE_FOCUSED_WORKSPACE`, `$NIMBLE_PREVIOUS_WORKSPACE`, `$NIMBLE_FOCUSED_APP`, `$NIMBLE_FOCUSED_BUNDLE_ID` | Events inspector ([events.html#hooks](events.html#hooks)) | existing |
| Hook empty status (`Not run yet`) and non-macOS tooltip (`Events run on macOS`) | Events inspector ([events.html#hooks](events.html#hooks)) | existing |
| `Workspace actions` summary list linking to each Workspace + `sh -c` 60-second privacy footer | Events inspector ([events.html](events.html)) | existing |

### 8. Workspace bar: main controls, widgets, AI usage and all 46 preset fields (`bar.html`, `bar-presets.html`, `dialogs.html`, `confirmations.html`)

| Current control, state or message | New home | Status |
| --- | --- | --- |
| `Show Workspace bar` master switch (`Leave room for the bar above tiled windows.`) | Bar inspector header ([bar.html](bar.html)) | existing |
| `Hide the macOS menu bar` notice + `Open System Settings` (when `menuBarAutoHide is false`) | Bar inspector ([bar.html](bar.html)) | existing |
| Clickable real-size Bar close-up (Built-in Notch and HISENSE External) highlighting widget rows | Centre lens under map ([bar.html](bar.html)) | new |
| Preset selector (`Default` read-only + user presets), `Default is read-only. Duplicate it to make your own.` | Bar inspector and read-only specimen ([bar.html](bar.html), [bar-presets.html#default-readonly](bar-presets.html#default-readonly)) | existing |
| Disabled control hint on Default: `Duplicate Default to change it.` | Read-only specimen ([bar-presets.html#default-readonly](bar-presets.html#default-readonly)) | existing |
| `Duplicate` preset → `New bar preset` dialog (explicit name and base) | Creation dialog ([dialogs.html#new-bar-preset](dialogs.html#new-bar-preset)) | changed |
| `Rename` preset → `Rename bar preset` dialog (up to 40 chars, explicit Save/Cancel) | Confirmations gallery ([confirmations.html#bar-preset-rename](confirmations.html#bar-preset-rename)) | changed |
| `Delete` preset → `Delete <name>?` confirmation dialog (switches bars back to Default) | Confirmations gallery ([confirmations.html#bar-preset-delete](confirmations.html#bar-preset-delete)) | new |
| Per-display `Layout`: `Default`, `Capsules`, `Centre wing`, `Full bar`, `Left rail`, `Right rail` | Bar inspector ([bar.html](bar.html)) | existing |
| Per-display widgets (`Up`, `Down`, On/Off): `Front app`, `Workspaces`, `AI usage`, `CPU`, `Memory`, `Battery`, `Volume`, `Clock` | Bar inspector, highlighted from bar lens ([bar.html](bar.html)) | changed |
| `AI usage display` (`Lowest balance` / `By provider`) | AI usage dialog ([dialogs.html#ai-usage](dialogs.html#ai-usage)) | changed |
| `Check interval` (`1, 2, 5, 10, 15, 30 minutes`) | AI usage dialog ([dialogs.html#ai-usage](dialogs.html#ai-usage)) | changed |
| AI usage providers (`Claude`, `Codex`, `GitHub Copilot`, `Antigravity` Add/Remove + login notes) | AI usage dialog ([dialogs.html#ai-usage](dialogs.html#ai-usage)) | changed |
| Preset section 1 `Layout`: `Theme` (`Glass`, `Black`) | Bar inspector and Preset section 1 ([bar.html](bar.html), [bar-presets.html#sec-layout](bar-presets.html#sec-layout)) | existing |
| Preset section 1 `Layout`: `Capsules` (`Grouped`, `Single`, `Tray`, `Tabs`) | Preset section 1 ([bar-presets.html#sec-layout](bar-presets.html#sec-layout)) | existing |
| Preset section 1 `Layout`: `Capsules sit` (`At the edges`, `Beside the notch`) | Preset section 1 ([bar-presets.html#sec-layout](bar-presets.html#sec-layout)) | existing |
| Preset section 1 `Layout`: `Rail sits` (`Centred`, `Under notch`) | Preset section 1 ([bar-presets.html#sec-layout](bar-presets.html#sec-layout)) | existing |
| Preset section 1 `Layout`: `Dividers` switch (`Hairlines between readings`) | Preset section 1 ([bar-presets.html#sec-layout](bar-presets.html#sec-layout)) | existing |
| Preset section 2 `Notch and Workspaces`: `Workspaces` (`At notch`, `Left if no notch`, `Left`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Notch` (`Black`, `Glass`, `Split`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Current` (`Pill`, `Ring`, `Bar`, `Dot`) | Bar inspector and Preset section 2 ([bar.html](bar.html), [bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Top flare` (`0` to `18 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Bottom radius` (`2` to `22 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Side padding` (`0` to `24 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Camera gap` (`0` to `30 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Slot width` (`18` to `36 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Slot height` (`16` to `30 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `Slot radius` (`2` to `15 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `External notch` (`24` to `40 pt`) | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 2 `Notch and Workspaces`: `External gap` switch | Preset section 2 ([bar-presets.html#sec-notch](bar-presets.html#sec-notch)) | existing |
| Preset section 3 `Glass`: `Text` (`Auto`, `Light`, `Dark`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Blur` (`0` to `60 px`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Tint` (`0` to `0.95`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Saturation` (`1` to `2.6×`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Rim light` (`0` to `1`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Highlight` (`0` to `1`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Edge` (`0` to `1`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Shadow` (`0` to `1`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Panel blur` (`0` to `80 px`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 3 `Glass`: `Panel tint` (`0.2` to `1`) | Preset section 3 ([bar-presets.html#sec-glass](bar-presets.html#sec-glass)) | existing |
| Preset section 4 `Shape`: `Height` (`20` to `36 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `Radius` (`0` to `18 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `Gap` (`0` to `18 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `Inner padding` (`0` to `10 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `Item spacing` (`0` to `8 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `From top` (`0` to `12 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `From side` (`0` to `40 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 4 `Shape`: `Panel radius` (`4` to `26 pt`) | Preset section 4 ([bar-presets.html#sec-shape](bar-presets.html#sec-shape)) | existing |
| Preset section 5 `Type`: `Face` (`Geist`, `Inter`, `SF`) | Preset section 5 ([bar-presets.html#sec-type](bar-presets.html#sec-type)) | existing |
| Preset section 5 `Type`: `Size` (`11` to `15 pt`) | Preset section 5 ([bar-presets.html#sec-type](bar-presets.html#sec-type)) | existing |
| Preset section 5 `Type`: `Weight` (`400` to `650`) | Preset section 5 ([bar-presets.html#sec-type](bar-presets.html#sec-type)) | existing |
| Preset section 5 `Type`: `Tracking` (`-0.03` to `0.03 em`) | Preset section 5 ([bar-presets.html#sec-type](bar-presets.html#sec-type)) | existing |
| Preset section 5 `Type`: `Figures` (`Proportional`, `Tabular`) | Preset section 5 ([bar-presets.html#sec-type](bar-presets.html#sec-type)) | existing |
| Preset section 6 `Motion`: `Speed` (`0.2` to `2×`) | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Preset section 6 `Motion`: `Bounce` (`0` to `1`) | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Preset section 6 `Motion`: `Stagger` (`0` to `90 ms`) | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Preset section 6 `Motion`: `Panels open` (`From capsule`, `Drop`) | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Preset section 6 `Motion`: `Notch sweep` switch | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Preset section 6 `Motion`: `Opening` switch | Preset section 6 ([bar-presets.html#sec-motion](bar-presets.html#sec-motion)) | existing |
| Runtime bar panels (Workspaces overview, CPU, Memory, AI usage, Battery, Sound, Clock) | Remain on the live bar itself; settings preview clicks inspect rather than execute ([bar.html](bar.html)) | existing |

### 9. Focus highlight (`focus.html`, `confirmations.html`, `platforms.html`)

| Current control, state or message | New home | Status |
| --- | --- | --- |
| `Highlight the focused window` master switch (disabled on Wayland / unsupported) | Focus inspector header ([focus.html](focus.html), [platforms.html#wayland](platforms.html#wayland)) | existing |
| Window close-up + `Showing <Preset>` + desktop signal simulator (`Normal`, `Workspace`, `Leader`, `Paused`) | Centre lens under map ([focus.html](focus.html)) | changed |
| Built-in presets: `Frame` (Default), `Aura`, `Spotlight`, `Corners`, `Tag`, `Flash` | Presets tab ([focus.html](focus.html)) | existing |
| User saved presets + `Custom` card (retained across preset trials) | Presets tab ([focus.html](focus.html)) | existing |
| `Save as preset` (max 32 chars, built-in collision guard, Replace warning) | Promoted to dialog ([confirmations.html#focus-save](confirmations.html#focus-save)) | changed |
| Delete saved focus preset (keeps current look under Custom) | Confirmation dialog ([confirmations.html#focus-delete](confirmations.html#focus-delete)) | new |
| `Customise` › `Shape`: `Style` (`Frame`, `Aura`, `Corners`, `Tag`, `None`) + None note | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Shape`: `Width` (`1` to `12 px`) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Shape`: `Roundness` (`Match window` switch + `0` to `24 px`) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Shape`: `Placement` (`Outside`, `On the edge`, `Inside`) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Colour`: `Colour` (`Accent`, `System`, `Workspace`, `Custom` + hex picker) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Colour`: `Opacity` (`10` to `100%`) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Colour`: `Blend` (`0` to `100%`, Frame and Tag only) | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Effects`: `Dim others` switch + `5` to `60%` slider | Customise tab ([focus.html](focus.html)) | existing |
| `Customise` › `Effects`: `Motion` (`Jump`, `Glide`, `Flash`) | Customise tab ([focus.html](focus.html)) | existing |
| `When it shows`: `Signals`, `Full screen`, `While moving`, `Skip these apps` textarea | When it shows tab ([focus.html](focus.html)) | existing |
| X11 uncomposited notice (`No compositor is running, so the mark is drawn solid…`) | Focus on Linux X11 ([platforms.html#x11](platforms.html#x11)) | existing |
| Wayland compositor snippet (`Hyprland`, `sway`, `niri`) + `Copy`, `Copied` and `Couldn't copy…` | Focus on Linux Wayland ([platforms.html#wayland](platforms.html#wayland)) | existing |
| Wayland unknown compositor warning and unsupported system warning | Focus on Linux Wayland ([platforms.html#wayland](platforms.html#wayland)) | existing |

---

## Open questions

1. **Default selection on Windows and Linux.** When a Windows or Linux user opens **Workspaces** with zero Workspaces configured, should Nimble select **Focus highlight** (the primary live desktop feature on those platforms) or stay on **Workspaces**?
2. **Dragging a Workspace between displays when an override exists.** Should dragging a Workspace pill between displays on the Desktop Map always open the **Display assignment** dialog so the user chooses between shared **Preferred display** and **On this Mac**, or update Preferred directly when no override is set?
3. **Opening the 46-control Bar preset editor.** On macOS, should **Edit all 6 sections** open as a dedicated inspector mode beside the bar close-up or as a wide sheet over the window?
4. **Resetting one bar preset section.** Would a per-section **Reset to Default** button inside each of the six preset sections help users who tweak Glass or Motion without wanting to delete the whole preset?
