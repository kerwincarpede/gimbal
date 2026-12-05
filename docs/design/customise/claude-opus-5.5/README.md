# Customise: Workspaces, Focus and Bar as one system

A design study for bringing Nimble's three desktop pages together. It is a proposal, not a description of Nimble today: each annotation and each row of the coverage table is marked **new**, **changed** or **existing**.

Open [index.html](index.html) in a browser to start, or [index.dark.html](index.dark.html) for the dark theme. Every page links to the index, to its other theme, and to the previous and next page. Buttons, map parts and cards go to the page that shows what happens next, and a small local script, [prototype.js](prototype.js), makes tabs, switches, single choices and Esc work in place. Pages wrap their notes below the app under 1700 px, so a 1440 px browser doesn't scroll sideways.

## The problem

Workspaces, Focus and Bar all change what the user sees on their displays, but they are three tabs that never mention each other:

- **Workspaces** is a list and an inspector, with six Setup screens below the list.
- **Focus** is a preview and three tabs of highlight settings.
- **Bar** is one long column of segmented controls and sliders, then each display's widgets, then AI usage.

Nothing explains how they connect: the bar's numbers are the Workspace order and the Workspace keys; the focus highlight can take the Workspace colour; the bar takes room that the window gaps start from; each display has its own bar layout and its own spacing. A new user doesn't know where to start, and Leader Cuts, which shows a keyboard you act on, is the only page that teaches by showing.

## The idea

One **Workspaces** page, built around a **map of the user's desktop**. The map draws every display as it is arranged, with the Workspace bar across its top, the current Workspace's windows tiled with the real gaps and layout, the focus highlight on the focused window, and a shelf of the Workspaces that live on that display. Every part of the picture is its own link, outlined and named on hover or keyboard focus, the way every key on the Leader Cuts keyboard is: the **bar** opens Workspace bar, the **highlighted window** opens Focus highlight, the **space between windows** opens Spacing, any **other window** or **shelf chip** opens its Workspace, the **bezel** or **caption** opens the display. Selecting a Workspace never switches to it. Under the map, **close-ups** show the selected part in detail: the Workspace keys as a keyboard, both bars at real size with every capsule clickable, the focused window with a signal simulator, the gaps with their values, the app rules on screen, or what runs when you switch. A five-step **setup guide** walks new users through Workspaces, keys, displays, the bar and the focus highlight, and each step changes the picture. Dialogs handle creating, moving after a drag, and removing; the bar's fine-tuning becomes a wide inspector so the bars stay in view; everyday controls stay in the inspector.

## Information architecture

**Toolbar:** Workspaces · Benches · Leader Cuts. The Focus and Bar tabs go; their pages become parts of Workspaces. Nimble still opens on the last page used; a saved Focus or Bar view opens Workspaces with that part selected. The bar's request to open its settings opens Workspaces with **Workspace bar** selected.

**Workspaces page**, in the Leader Cuts arrangement:

| Area | Holds |
| --- | --- |
| Management strip | Unchanged states and actions. More adds **Show setup guide** and **Open tiling.toml**. |
| List (left) | **Workspaces** in order (drag or ⌥ ↑ ⌥ ↓); **On screen**: Workspace bar (macOS), Focus highlight, Displays; **How windows behave**: Keys, Layout and animation, Spacing, App rules, Events. A **Setup n of 5** chip while the guide is unfinished. Folds to a rail. |
| Your desktop (centre) | **Map** or **Table** (a toggle in its header); one or two close-ups under it. |
| Inspector (right) | The selected Workspace, bar, highlight, display or setting. Widens to 560 px for the bar's look editor, folding the list. |

**Why merge rather than nest or keep three tabs.** Every one of these settings changes the same picture, and the most useful explanation of each is to show the others: the bar slot that a Workspace's number fills, the window its colour marks, the room the bar leaves for the gaps. Three tabs can only say this in text. Nesting Focus and Bar as sub-tabs would keep the long Bar column and still hide the links. One page with one picture shows them, and the inspector keeps each part's controls together.

**Why the bar's values move to a look editor.** The bar has 46 look values. People pick a look often and fine-tune it rarely, so the inspector keeps the look, each display's layout and widgets, and Theme and Current for a writable look. The editor is a wide inspector state, not a modal, so the bars on the map and at real size stay visible and follow each change.

**How Benches and Leader Cuts link in.** A Workspace action can switch to a Bench, and a Workspace's Links card lists the Benches that land on it; both open the Bench on Benches. The keys keyboard follows the Leader Cuts keyboard's look, and key conflicts name the Leader Cut that holds a key. Neither page changes.

**Ideas borrowed from the other studies.** From Astra: per-part hit areas on the map and on the bar close-up, the line "Selecting a Workspace here doesn't switch to it", the bar's look editor beside its preview, a small script with working Esc and real reflow. From Gemini: the Map and Table toggle, the focus signal simulator, named starter sets in the guide, and a one-screen New Workspace with a pre-filled key.

## Pages

| # | Page | Shows |
| --- | --- | --- |
| 01 | [First run](first-run.html) | Empty state: your own displays, free keys, the setup guide, the returning-user chip, upgrade and file notices |
| 02–06 | [Setup guide](guide-1.html) | [Workspaces and starter sets](guide-1.html), [keys](guide-2.html), [displays](guide-3.html), [bar](guide-4.html), [focus](guide-5.html) |
| 07 | [Main view](desktop.html) | List, map with clickable parts, keys and "what runs when you switch" close-ups, Workspace inspector |
| 08 | [Table view](assignments.html) | Every Workspace's display, with inline selects |
| 09 | [A Workspace in detail](workspace.html) | Inline display pickers and override, actions with results, a refused key, Bench links |
| 10–12 | [New Workspace](new-workspace.html) | [One screen with keys pre-filled](new-workspace.html), or step by step: [display](new-workspace-display.html), [keys](new-workspace-keys.html) |
| 13 | [Add an action](add-action.html) | Command, Bench, app or URL |
| 14 | [Move to a display](assign-display.html) | After a drag: every computer or only this Mac |
| 15 | [Remove a Workspace](remove-workspace.html) | Destructive confirmation in context |
| 16 | [Small dialogs](confirmations.html) | Rename, restore, suggested keys, clear keys, look rename and delete, save a focus preset, errors |
| 17 | [Focus highlight](focus.html) | Presets on the map; signal simulator; when the mark doesn't show |
| 18 | [Focus, Customise](focus-customise.html) | Workspace colours on the map; When it shows |
| 19 | [Workspace bar](bar.html) | Both bars at real size; looks; each display's layout and widgets (live tabs) |
| 20 | [Your own look](bar-night.html) | Night selected: Theme and Current inline |
| 21 | [New bar look](bar-preset-new.html) | Name and starting point |
| 22–27 | [Look editor](bar-editor-layout.html) | [Layout](bar-editor-layout.html), [Notch and Workspaces](bar-editor.html), [Glass](bar-editor-glass.html), [Shape](bar-editor-shape.html), [Type](bar-editor-type.html), [Motion](bar-editor-motion.html) |
| 28 | [Default, read-only](bar-editor-default.html) | All 46 values, each disabled with "Duplicate Default to change it." |
| 29 | [AI usage](ai-usage.html) | Providers, interval and display; what reaches the network |
| 30 | [A display](display.html) | Its Workspaces, bar and spacing; every Workspace's display |
| 31 | [Display disconnected](disconnected.html) | HISENSE unplugged: ghost display, waiting Workspaces |
| 32 | [Keys](keys.html) | Four live keyboards, recording and conflicts, all 25 window keys |
| 33 | [Spacing](spacing.html) | Gaps measured on the real layout, per display |
| 34 | [App rules](app-rules.html) | Rules on screen; the rule editor, IDs, releasing, overlay app; empty and no-match states |
| 35 | [Add a rule](add-rule.html) | Both steps |
| 36 | [Events and layout](setup-more.html) | What runs when you switch; Layout and animation |
| 37 | [States](states.html) | Every strip state, and the map in each |
| 38 | [Narrow window](narrow.html) | A live, resizable frame that reflows under 860 points; keyboard, screen readers and focus return |
| 39 | [Windows and Linux](platforms.html) | No bar, no management, focus fallbacks; a table of differences |

Every page has a `.dark.html` copy.

## Coverage

Every control, state and message on today's three pages, and where it lives now. **Existing** means the same control and wording in a new place; **changed** means it works differently; **new** is added by this design.

### Toolbar and navigation

| Today | New home | |
| --- | --- | --- |
| Focus tab | List → On screen → Focus highlight; the highlighted window on the map | changed |
| Bar tab (macOS only) | List → On screen → Workspace bar; the bar on the map (macOS only) | changed |
| Bar's "open the Bar page" request | Opens Workspaces with Workspace bar selected | changed |
| Last page used is remembered | A saved Focus or Bar view opens Workspaces with that part selected | changed |
| Open App rules from a Bench's Arrange warning | Opens Workspaces with App rules selected | existing |
| — | Map or Table toggle, remembered on this computer ([08](assignments.html)) | new |

### Workspaces: loading, notices and saving

| Today | New home | |
| --- | --- | --- |
| Loading Workspaces… | Above the map ([01](first-run.html)) | existing |
| Load error, problem or failed save, with Reload and Open tiling.toml | Above the map | existing |
| Manager notice with Dismiss | Above the map | existing |
| Upgrade notice (Open tiling.toml, Dismiss) and upgrade error (Try again) | Above the map; upgrades start the guide at step 4 | existing |
| Save line: Changes save as you go, Saving…, Changes not saved., Saving unavailable. | Every inspector header ([37](states.html)) | existing |
| Announcements and toasts (Created, Renamed, Removed, moved to position…, Action added…, Saved to tiling.toml.) | Unchanged | existing |

### Management strip ([37](states.html))

| Today | New home | |
| --- | --- | --- |
| Managing windows (displays and windows tiled; hidden windows; no Workspaces) | Strip | existing |
| Window management is off, with Turn on (and its busy reason) | Strip | existing |
| Paused, with Resume | Strip; dashed highlight on the map | existing |
| Needs Accessibility access: Open permissions, disabled Turn on | Strip | existing |
| Another window manager: Check again | Strip | existing |
| tiling.toml has a problem: Open tiling.toml | Strip | existing |
| A Bench is placing windows | Strip | existing |
| Waiting for windows to come back; Some windows couldn't come back: Bring all windows back | Strip | existing |
| Fallback reason while a display is away | Strip ([31](disconnected.html)) | existing |
| Window management is available on macOS | Strip on Windows and Linux ([39](platforms.html)) | existing |
| Pause and Resume | Strip | existing |
| More: Turn off, Restore positions… (dialog), Bring all windows back | Strip; dialog on [16](confirmations.html) | existing |
| More: Show setup guide, Open tiling.toml | Strip | new |
| Another app holds some keys / Nimble's keys are off, with Keys | Under the strip | existing |
| Key action failed | Under the strip | existing |

### Workspace list

| Today | New home | |
| --- | --- | --- |
| Workspaces heading, New (disabled while saving or on a file problem), fold and resize | List header | existing |
| Count, or No Workspaces yet | List | existing |
| Row: plate, name, Focused, Active, Waiting · on … when selected, display, switch key | List; the same states on map chips | existing |
| Listbox keys (↑ ↓, Enter, ⌥ ↑ ⌥ ↓) and drag to reorder, with the hint | List | existing |
| + Add a Workspace | List, now "Name, colour, display and keys"; also + on each display's shelf and on a free key | changed |
| Setup entries and their summaries (Displays, Layout and animation, Keys, App rules, Spacing, Events, including "n failed") | List, in two groups: On screen and How windows behave | changed |
| Setup n of 5 chip | List header | new |

### Empty inspector

| Today | New home | |
| --- | --- | --- |
| Set up your Workspaces, New Workspace, "Changes save to tiling.toml…", Open tiling.toml | Set up your desktop guide ([01](first-run.html)); Open tiling.toml in More | changed |
| — | Five-step walkthrough with starter sets ([02–06](guide-1.html)) | new |

### Workspace inspector ([07](desktop.html), [09](workspace.html))

| Today | New home | |
| --- | --- | --- |
| Large plate, name as a rename button, "Workspace n of N · Focused/Active" | Inspector header; rename opens the Rename dialog | existing |
| Switch to, and its reasons (already focused; resume to switch; bring windows back; wait for the current change; fix tiling.toml) | Inspector header | existing |
| More: Rename, Move up, Move down, Remove… | Inspector header | existing |
| Preferred display picker (Main display, "· Not connected") and "Shared with your other computers" | Display card, inline as today; also the table view | existing |
| On this Mac picker (Same as preferred), Clear this display override | Display card, inline as today; also the table view | existing |
| — | Drag a chip to another display: the Move dialog asks every computer or only this Mac ([14](assign-display.html)) | new |
| Showing on / Display when selected, and "… is disconnected. This Workspace falls back to …" | Display card | existing |
| Colour: Auto, six plates, a custom #rrggbb swatch | Colour card | existing |
| Colour previews in the bar slot and on a focus ring | Colour card | new |
| When you switch to / When you leave: list, grip, drag and ⌥ ↑ ⌥ ↓, remove, last result (Ran … / Failed · …) | Action cards | existing |
| Add action menu and inline forms (command help, Bench select, app picker or text, URL; their problems; Make a Bench first) | Add an action dialog ([13](add-action.html)) | changed |
| "Workspace actions run on macOS."; run-order note | Under the action cards | existing |
| — | What runs when you switch to this Workspace, as a close-up | new |
| Keys and links: keys | Keys card, now recordable | changed |
| Keys and links: Bench links, display on this Mac, commands to edit by hand, windows and parked, "No keys or links yet" | Links card | existing |

### Workspace dialogs ([10–12](new-workspace.html), [15](remove-workspace.html), [16](confirmations.html))

| Today | New home | |
| --- | --- | --- |
| New Workspace: Name and its errors, Colour, Preferred display, Place it | One screen, plus Step by step… | changed |
| — | Switch and send-and-follow keys pre-filled with the next free number; Only this Mac on the step-by-step display screen | new |
| Rename: Continue, then what moves and commands that mention the old name | Unchanged | existing |
| Remove: destination, last-Workspace text, ordered steps, what goes, Remove … | Unchanged | existing |
| Saving…, errors, Reload when stale, Bring all windows back on a failed removal | Unchanged | existing |

### Displays ([08](assignments.html), [30](display.html), [31](disconnected.html))

| Today | New home | |
| --- | --- | --- |
| A card per display listing its Workspaces with status | Map shelves; Display inspector → Workspaces here | changed |
| Table: Preferred, Override, Resolved display, "… is disconnected" | Table view, now editable; also Display inspector → Every Workspace's display | changed |
| No connected displays were reported. | Display inspector | existing |
| A display that is away | Ghost display on the map with waiting chips | new |

### Layout and animation ([36](setup-more.html))

| Today | New home | |
| --- | --- | --- |
| Tiles or Accordion, with Accordion offset and Edit in Spacing | Inspector; the map draws the layout | existing |
| toggle-layout key text | Inspector | existing |
| Animate retiling, Duration (0 to 500 ms), Easing, Reduce motion note | Inspector | existing |
| Floating windows: text, float key, Floats · n (opens App rules), overlay follows focus | Inspector | existing |

### Keys ([32](keys.html))

| Today | New home | |
| --- | --- | --- |
| Intro (macOS, and "Saved here and used on your Mac") | Inspector | existing |
| Use the suggested keys… dialog (Workspaces and Windows tables, skipped reasons, Add n keys, nothing to add) | Dialog ([16](confirmations.html)); also guide step 2 | existing |
| Match digit keys to the order, and the skipped list | Inspector | existing |
| Clear Workspace keys inline confirmation | Dialog | changed |
| Table of switch and send-and-follow keys; "Add a Workspace to give it keys." | Inspector; also the Switch and Send and follow keyboards | existing |
| Recorder: Press keys…, held modifiers, also …, 14-second stop, Backspace clears, Esc cancels | Inspector and keyboard close-up | existing |
| Conflicts (Use it here, Keep …), reserved keys, refused keys | Inline, under the key | existing |
| Previous, Next, Back; At the ends: Stop or Wrap around, disabled reasons, mixed warning, explanation; "Leader Cuts keep their own setting." | Inspector; Step keyboard | existing |
| Windows: Focus, Move, Join grid; 13 single commands with hints; built-in Show or hide Nimble | Inspector, all 25 drawn; Windows keyboard | existing |
| Keys as a keyboard you select | Close-up | new |

### App rules ([34](app-rules.html), [35](add-rule.html))

| Today | New home | |
| --- | --- | --- |
| Platform text, Add rule, filter, All / Floats / Excluded, empty and no-match states, Clear filter | Inspector; states below it | existing |
| Rule editor (Use Workspace layout, Float on its Workspace, Exclude from management; Save or Remove rule; IDs with Remove; Add another ID with Saved as) | Inspector, a rule open | existing |
| Overlay app (Choose app, Change app, Turn off, text entry) | Inspector | existing |
| Releasing and Not released yet, Try again, Bring all windows back | Inspector | existing |
| Loading, errors, problem with Open tiling.toml | Inspector | existing |
| Add rule dialog: last app, search, manual ID and Saved as, the choice, What each rule means, Applies within a second | Dialog, both steps | existing |
| — | Rules on screen: a floating, an excluded and an overlay app | new |

### Spacing ([33](spacing.html))

| Today | New home | |
| --- | --- | --- |
| Preview with display picker, bar space, notes | Map and the spacing close-up, per display | changed |
| Between windows (Same both ways), Around the edge (Same on every side), Accordion offset | Inspector | existing |
| Each display: own spacing, inherited values in grey, summary | Inspector; also Display inspector | existing |
| Displays that are away, with Remove | Inspector | existing |

### Events ([36](setup-more.html))

| Today | New home | |
| --- | --- | --- |
| Intro (macOS and elsewhere) | Inspector | existing |
| Two hook cards: command, placeholder, variables, last result (Not run yet, Ran …, Failed), error, Clear, Run now, "Events run on macOS" | Inspector | existing |
| Workspace actions, with a link to each Workspace | Inspector | existing |
| sh -c, 60 seconds, no network | Inspector | existing |
| "Saving a command runs it once…" after the fields | Above the fields, so it's read before typing | changed |
| What runs when you switch | Events close-up | new |

### Focus ([17](focus.html), [18](focus-customise.html), [39](platforms.html))

| Today | New home | |
| --- | --- | --- |
| Title, sub, Highlight the focused window (disabled where it can't be drawn) | Inspector header | existing |
| Large preview, Showing …, its hint | The map and the focus close-up | changed |
| — | Signal simulator (Normal, Workspace colour, Leader menu, Paused); full screen, moving and skipped examples | new |
| Save as preset inline form (name, Save or Replace, Cancel, problems, "Replaces your preset…") | Save as preset dialog | changed |
| Presets, Customise, When it shows tabs, remembered | Inspector | existing |
| Frame (Default), Aura, Spotlight, Corners, Tag, Flash, your own, Custom | Presets tab | existing |
| Delete your own preset (toast) | Delete confirmation | changed |
| "Change any part of the look under Customise…" and Customise | Presets tab | existing |
| Shape (Style, Width, Roundness and Match window, Placement), no-mark note | Customise tab | existing |
| Colour (Accent, System, Workspace, Custom and picker), Workspace hint, Opacity, Blend | Customise tab; the map shows Workspace colours | existing |
| Effects (Dim others, Motion) | Customise tab | existing |
| Signals, Full screen, While moving, Skip these apps | When it shows tab | existing |
| X11 without a compositor; Wayland snippet with Copy (Copied / Couldn't copy) or note; not available | Inspector, under the header | existing |
| "Couldn't save: …" toast | Unchanged | existing |

### Bar ([19](bar.html)–[29](ai-usage.html))

| Today | New home | |
| --- | --- | --- |
| Workspace bar title and sub | Inspector header | existing |
| Show Workspace bar | Inspector header; guide step 4 | existing |
| Hide the macOS menu bar, Open System Settings | Inspector; guide step 4 | existing |
| Preset select | Look cards | changed |
| Default is read-only… / Changes show on every bar… | Look card | existing |
| Duplicate | New preset… and Duplicate and edit… dialog | changed |
| Rename (inline field) | More → Rename… dialog | changed |
| Delete | More → Delete… with confirmation | changed |
| Layout: Theme, Capsules, Capsules sit, Rail sits, Dividers | Look editor → Layout ([22](bar-editor-layout.html)); Theme also inline for your own look | changed |
| Notch and Workspaces: Workspaces, Notch, Current, Top flare, Bottom radius, Side padding, Camera gap, Slot width, Slot height, Slot radius, External notch, External gap | Look editor ([23](bar-editor.html)); Current also inline | changed |
| Glass: Text, Blur, Tint, Saturation, Rim light, Highlight, Edge, Shadow, Panel blur, Panel tint | Look editor ([24](bar-editor-glass.html)) | changed |
| Shape: Height, Radius, Gap, Inner padding, Item spacing, From top, From side, Panel radius | Look editor ([25](bar-editor-shape.html)) | changed |
| Type: Face, Size, Weight, Tracking, Figures | Look editor ([26](bar-editor-type.html)) | changed |
| Motion: Speed, Bounce, Stagger, Panels open, Notch sweep, Opening | Look editor ([27](bar-editor-motion.html)) | changed |
| "Duplicate Default to change it." on every disabled value | Look editor, read-only ([28](bar-editor-default.html)) | existing |
| Each display: name, notch description, layout (Default, Capsules, Centre wing, Full bar, Left rail, Right rail) | On each display card, as pictures, with HISENSE and Built-in tabs | changed |
| Widgets per display: on or off | On each display card | existing |
| Widgets: Up and Down | Drag and ⌥ ↑ ⌥ ↓ | changed |
| AI usage display, Check interval, providers Add and Remove, problem | AI usage dialog from Providers… | changed |
| Bar settings error | Inspector | existing |
| Both bars at real size, each capsule opening its widget row, the notch opening the look editor | Bar close-up | new |

### The bar's runtime panels

The panels the bar itself opens are not settings and don't change: **Workspaces overview** (from the current Workspace or +N), **CPU** ("Last minute, every 2 s"), **Memory** ("Used out of installed"), **AI usage** (limits, last checked, Refresh), **Battery**, **Sound** and **Clock**. Panels still open with the motion the look sets (From capsule or Drop). The bar close-up lists them so the user sees what each reading opens. Selecting the current Workspace in the bar still opens the overview; the bar never opens this page except through its own request to open its settings.

### Limits and validation, unchanged

| Field | Limit or rule |
| --- | --- |
| Workspace name | Required; names ignore case (“Code already uses that name.”); no control characters |
| Spacing values | Whole numbers from 0 to 5000 points (“Enter a whole number from 0 to 5000.”); saved after 600 ms, on Enter or on leaving the field; empty per-display fields inherit |
| Animation duration | 0 to 500 ms |
| Key recording | Listens for up to 14 seconds (“Stopped listening. Choose the key again to record one.”); Esc cancels; Backspace clears |
| Event commands | `sh -c`, one at a time, 60-second limit; saving runs the command once while Nimble manages windows; Run now reports that run if it was within 10 seconds |
| Workspace action command | “Enter a command to run.”; same limits as events |
| Workspace action URL | Checked before it is added |
| Bar look name | Up to 40 characters; copies are named “Default copy”, “Default copy 2” |
| Bar look values | Ranges as drawn in the look editor; saved 120 ms after the last change |
| Focus preset name | Up to 32 characters; a taken name offers Replace |
| Focus values | Width 1 to 12 px; Roundness Match window or 0 to 24 px; Opacity 10 to 100%; Blend 0 to 100%; Dim others 5 to 60% |
| AI usage interval | 1, 2, 5, 10, 15 or 30 minutes; Claude at most every 10 minutes; 10 to 30 minutes of back-off after a 429 |

### Focus return

| After | Focus goes to |
| --- | --- |
| Closing any dialog, by a button or Esc | The control that opened it |
| Creating a Workspace | The new Workspace, selected, with its inspector open |
| Renaming a Workspace | The same Workspace, still selected |
| Removing a Workspace | The Workspace now in its place, or the list when none is left |
| Back or Esc in a narrow window | The list row that opened the inspector |
| Opening a Setup page from the strip (Keys) or from another page (App rules, Spacing) | That page's heading |
| Done in the look editor | The Look card in the Workspace bar inspector |

## Platforms

- **macOS** has everything.
- **Windows and Linux** have no Workspace bar anywhere (list item, map, close-up, guide step) and no window management; the strip says settings are kept for the Mac, and the map is labelled a preview. Workspace actions and events are saved but run on macOS.
- **The notch** and the values that only matter around it (Capsules sit, Rail sits, the notch tab values) exist only with the bar, so only on macOS. A macOS display without a camera gets a notch tab.
- **Focus highlight** works on macOS, Windows and Linux X11 (solid without a compositor). On Wayland the switch is disabled and a compositor snippet or note replaces it.

See [39 Windows and Linux](platforms.html).

## Open questions

1. **Page name.** This study keeps **Workspaces**, because the Workspace ties the parts together and is in the glossary. "Desktop" says more about the bar and highlight but adds a word. Which does the owner prefer?
2. **Windows on the map.** The Workspaces study decided rows show state, not windows. The map needs only each Workspace's window count, the focused window's app name and the layout, not a live window list; it draws sample tiles from those. Is that acceptable, or should the map show app names only for the focused window?
3. **The focus highlight without Workspaces.** It works with management off and on Windows and Linux. It now sits under Workspaces → On screen. Is that discoverable enough for someone who only wants the highlight, or should Settings also link to it?
4. **Confirm or undo.** Deleting a bar look or focus preset gains a confirmation. An Undo toast would be lighter; which fits Nimble better?
5. **Guide step 4's Black shortcut** saves a copy of Default named Black. Keep it, or show only the Default look in the guide?
6. **More than two displays.** The map scales displays to fit side by side. With three or more, or stacked displays, should it follow the macOS arrangement exactly or a simplified row?
7. **Theme and Current inline.** For a writable bar look the inspector shows two values inline. Are those the right two?

## Reading and editing the pages

- Pink numbered markers match the notes on each page: to the right of the app on wide screens, below it under 1700 px.
- Hover any part of a map or bar close-up to see its name; every one is a link.
- Focused is a filled dot, active a hollow square, waiting an arrow, not connected a dashed outline: status never relies on colour alone.
- Examples are synthetic: HISENSE is the main display and has no notch; the built-in display has one. Code, Web, Chat, Design and Docs prefer HISENSE; Mail and Notes the built-in display. ⌥ and a digit switches; ⌥ ⇧ and a digit sends and follows.
- Tokens, type and components match `src/nimble/src/App.css`. `nimble.css` is the Workspaces study's copy of those tokens and components, with this study's pieces added at the end.
- `prototype.js` is the only script: tabs, switches, single choices, the narrow window's list and detail views, and Esc to close a dialog. Nothing is saved. Pages make no network requests beyond the Google Fonts stylesheet the earlier studies use. Edit the light and `.dark.html` copies together.
