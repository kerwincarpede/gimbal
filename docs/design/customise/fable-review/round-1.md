# Review round 1 of 2: Customise design studies

Commits reviewed: Astra 64dab4f, Opus 6c3cac2, Gemini f37aa67. Only Opus reaches the bar of 8 this round.

How I checked: I read each README and coverage table, rendered about 55 pages and states in Chrome at 1440 px (plus 760 and 800 px), clicked through the first-run flows, tabs and dialogs, ran a link check on every page, and searched each study's mockups for about 130 control and state strings taken from the source. I did not open every page of every study.

## 1. Scores

| Study | Cohesion | Central visual | Onboarding | Dialogs | Coverage | Craft | Overall |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Opus | 9 | 8 | 9 | 8 | 8 | 7 | **8** |
| Astra | 6 | 7 | 6 | 7 | 8 | 7 | **7** |
| Gemini | 7 | 7 | 7 | 7 | 6 | 6 | **6** |

## 2. Best ideas by criterion

- **Cohesion: Opus.** The desktop map stays on screen for every part (Workspace, bar, highlight, gaps, display, keys, events), with one list on the left and one inspector on the right. Gemini has the same three-tab information architecture but drops the map on Bar and Focus. Astra keeps three sub-tabs with three separate previews.
- **Central visual: Opus for the model, Astra for the prototype.** Opus's lens under the map (keys keyboard, bar at real size, focused window, gaps, "what runs when you switch") is the best idea in the round. Astra's scene is the only one where the bar, each window, each display and each bar reading are separately clickable and actually open their inspector. Gemini's **Visual map / Assignment table** toggle is a neat home for the old Displays table.
- **Onboarding: Opus.** The empty state shows the user's own displays with a five-step checklist in the inspector, and a **Setup n of 5** chip for returning users. Gemini's starter templates (Developer, Two displays, Minimal) and Opus's quick picks are both worth keeping. Astra's guide is the only one that is a fully working click-through, but it is thin.
- **Dialogs: Opus, narrowly.** It has guided New Workspace in three steps with **Create now** at each, Add an action as four cards, and one page of every small dialog with its error states. Gemini's optional switch key inside New Workspace is the best single dialog idea. Astra's dialogs are the best scoped: bar appearance stays inline beside the preview.
- **Coverage: Astra's ledger, Opus's mockups.** Astra's ledger is the most exhaustive (it even covers the runtime bar panels and validation limits). Opus draws the most states: every strip state on the map, the stale-save and name-error dialogs, and a platform table.
- **Craft: no clear winner.** Astra is the only study that is truly responsive and scripted. Opus looks most like Nimble but ships a broken link and a layout bug. Gemini's copy breaks the writing standard most.

## Feedback for Astra

**Scores: Cohesion 6 · Central visual 7 · Onboarding 6 · Dialogs 7 · Coverage 8 · Craft 7 · Overall 7**

**What is strongest (others should learn from it)**

- Your scene is a real prototype. On `workspaces.html` the bar, both windows, each display caption and each chip are separate links that open the right inspector, and the bar readings on `bar.html` do the same. Neither other study wires this up as fully.
- "Selecting a Workspace here does not switch to it", with **Switch to** as a separate action, is the clearest statement of inspect versus act in the round.
- The ledger is the most thorough: validation limits, focus return, the runtime panels, "saving a command runs it once".
- The pages reflow at 760 px in a real browser, the dialogs are native and Esc works, and bar appearance stays inline next to its preview instead of going into a modal.
- The Bar inspector's split between **All displays** and **This display** is the clearest answer to "what does this change affect".

**Changes needed to reach 8, most important first**

1. **Keep the scene on screen everywhere.** `keys.html`, `spacing.html`, `layout.html`, `rules.html`, `events.html` and `displays.html` drop the map and turn the inspector into a second copy of the Desktop settings list. That is navigation, not an inspector. Keep the map (or the relevant close-up) in the left column and put the setting's controls in the inspector.
2. **Collapse the three sub-tabs into one scene.** **Workspaces / Bar / Focus** under **Desktop** is the old three tabs one level down, each with its own preview. Make them selections on one map (you already have the hotspots) so that choosing the bar or a window changes the inspector and a close-up, not the page.
3. **Give keys a visual.** `keys.html` and `guide-keys.html` are tables. The brief asks for something like the Leader Cuts keyboard. Add a keyboard strip showing the modifier and the digits in Workspace colours, with free keys dashed.
4. **Make the guide teach by changing the picture.** `welcome.html` and the four `guide-*.html` pages are centred cards with no desktop. Run the guide beside the map so each step adds something visible: chips, keycaps, chips moving to a display, the bar, the highlight. Add starter sets so step 1 is one click.
5. **Draw states as UI, not as spec.** `management.html` contains lines such as "Show the recovery error." and "With isolation, report windows hidden on other Workspaces." Use the real strings from `managementState.ts` with example values. Show each state in the strip in its real place, not as a stack of cards.
6. **Expand `platform.html`.** It is one table and a snippet. Show the Windows and Linux strip ("Window management is available on macOS" with its sub-line and no **Turn on** or **More**), the Workspaces view without the Bar tab, **Run now** disabled with "Events run on macOS", "Workspace actions run on macOS.", the X11 no-compositor note, and the Copied / Couldn't copy states.
7. **Fill the mockup gaps my search found.** These strings from the source appear in your ledger but in no page: "Hide the macOS menu bar" (you reworded it and put it behind a closed disclosure at the bottom of `bar.html`; it should be a visible notice when it applies), the **Full screen** and **While moving** rows on `when.html`, "Make a Bench first" on `action.html`, "Shared with your other computers", the Switch to disabled reasons other than already focused, "Releasing" / "Not released yet" on `rules.html`, and the **Use the suggested keys…** label on `keys.html` (yours says "Use suggested keys…").
8. **Look like Nimble.** The pages render in the system font because no web font loads; the existing studies load Instrument Sans and IBM Plex Mono from Google Fonts and the brief allows that. The 40 px page headings ("Your desktop", "Workspace bar") and the lack of a window frame make it read as a website. Use the app's own chrome and heading sizes.
9. **Add notes per page.** There are no annotations saying what is existing, changed or new, so a reader has to cross-reference the ledger by hand. Add a notes column, and give each ledger row its page link.

**Borrow from the others**

- **Cohesion, from Opus:** the single persistent layout of list (Workspaces, then **On screen**, then **How windows behave**), map and inspector. Your Desktop settings grid under the map becomes that list.
- **Central visual, from Opus:** the lens under the map. Put a keys keyboard there for a Workspace, the bar at real size for the bar (you have this on `bar.html`), the gap diagram for spacing (yours from `spacing.html`), and Opus's "what runs when you switch" strip for Events.
- **Central visual, from Gemini:** the **Visual map / Assignment table** toggle, as the home for `displays.html`.
- **Onboarding, from Opus:** the checklist in the inspector on the empty state, the **Setup n of 5** chip, and "upgrades start with steps 1 to 3 ticked". **From Gemini:** starter templates.
- **Dialogs, from Opus:** a `confirmations`-style page showing the error states (stale file with **Reload**, duplicate name). **From Gemini:** the optional switch key in `new.html`.
- **Coverage, from Opus:** the map drawn in each state (off, paused with dashed highlight, leader menu amber, accordion) and the differences table on its platforms page.
- **Craft, from Opus:** numbered markers with EXISTING / CHANGED / NEW notes, and the colour card that previews the plate in a bar slot and on a focus ring.

## Feedback for Opus

**Scores: Cohesion 9 · Central visual 8 · Onboarding 9 · Dialogs 8 · Coverage 8 · Craft 7 · Overall 8**

You pass, but only just on craft. Fix the items below to stay above 8.

**What is strongest (others should learn from it)**

- One page, one picture. The map stays put while the list and inspector change, so the links between the three old pages are visible: the colour card showing the bar slot and focus ring, the map wearing Workspace colours on `focus-customise.html`, the bar taking room from the gaps.
- The lens. Keys as a keyboard with free keys dashed, the bar at real size, and "what runs when you switch from Code to Mail" on `setup-more.html` are the best new ideas in the round.
- First run: the user's own displays, a five-step checklist that changes the picture, quick picks, and the **Setup 2 of 5** chip for returning users.
- `states.html` draws the map in every state, and `confirmations.html` shows the error states of the dialogs.
- The copy follows the writing standard: no ampersands, no dashes as punctuation, plain sentences.

**Changes needed to stay above 8, most important first**

1. **Fix the broken link.** The Workspace name's rename button links to `rename.html` (and `rename.dark.html`), which does not exist, on 10 pages in each theme: `desktop`, `workspace`, `add-action`, `assign-display`, `disconnected`, `narrow`, `new-workspace`, `new-workspace-display`, `new-workspace-keys`, `remove-workspace`. Point it at `confirmations.html#…` or add the page.
2. **Make the parts of the map separately selectable.** The README says every part of the picture is a button, but in the pages each display is one link to `display.html`; the bar and the highlighted window cannot be clicked. Only the "Select any part to change it" row reaches `bar.html` and `focus.html`. Give the bar, the focused window and the gaps their own hit areas, as Astra does. Once they work, consider whether the parts row is still needed or is just a legend.
3. **Draw the rest of the bar editor.** In `bar-editor.html` only **Notch and Workspaces** is drawn; **Layout**, **Glass**, **Shape**, **Type** and **Motion** are `href="#"`. That is 34 of the 46 values listed but not shown, in the dialog that carries your biggest "changed" claim. Add a page or anchor per section, and show the Default read-only state with "Duplicate Default to change it." on a control.
4. **Make the in-page tabs clickable.** The lens tabs (**Switch**, **Send and follow**, **Step**, **Windows**), the **HISENSE / Built-in** toggles on `bar.html` and the look cards are inert buttons, and there is no script. Link them to the page that shows the result, or add a small script as the other two studies do. "Show all 25" on `keys.html` also goes nowhere, so the 13 single window commands are never drawn in the inspector.
5. **Fix the width.** Every page is 1760 px wide, so a 1440 px browser scrolls sideways and the top navigation bar stops short of the page. Let the notes column wrap below the app frame under about 1700 px.
6. **Fix `narrow.html`, panel 3.** The focus close-up overlaps the tab row and the first row of preset cards. Also, the three panels are fixed-width mock-ups side by side; say so, or make one page that actually reflows.
7. **Fix the clipped labels.** "Focused · HISEN" in the list row on every page, "Press…" on the recording keycap, and the overlapping "Focus left / Focus d… / Focus up / Focus ri…" labels on the Windows keyboard in `keys.html`. A stray marker 5 sits below the inspector on `focus.html`.
8. **Draw App rules properly.** `setup-more.html` shows three rows and the overlay card. The rule editor (Use Workspace layout, Float on its Workspace, Exclude from management), the IDs list, **Releasing** / **Not released yet** with **Try again**, the empty and no-match states, and the Add rule dialog appear only as a note. The coverage table marks them "existing"; link the row to the Workspaces study pages or draw them.
9. **Reconsider moving the display pickers behind `Change…`.** Today **Preferred display** and **On this Mac** are inline selects. Your Display card is read-only and needs a dialog (or a drag) for a common change. Keep the two selects inline and use the dialog only for the drag-and-drop question "every computer or only this Mac".
10. **Use the empty space under the lens.** On `desktop.html`, `bar.html` and `focus.html` the centre column is half empty while the inspector scrolls. Let the lens grow, or move something useful there (the Workspace's actions timeline, for example).

**Borrow from the others**

- **Central visual, from Astra:** per-part hit areas on the map and on the bar close-up (each reading opens its widget row), and the explicit line "Selecting a Workspace here does not switch to it". Put that line in the map header in place of "Drag a Workspace onto another display to move it", or beside it.
- **Central visual, from Gemini:** the **Visual map / Assignment table** toggle in the map header, as a faster route to "Every Workspace's display" than the Display inspector. Also the focus signal simulator (**Normal / Workspace colour / Leader / Paused**) as a control on your focus lens; you currently show those states only on `states.html`.
- **Onboarding, from Gemini:** named starter sets (Developer, Two displays, Minimal) alongside your quick picks in `guide-1.html`.
- **Dialogs, from Astra:** keep appearance editing next to its preview. Astra's `bar-style.html` puts the six sections in the inspector with the bar preview always visible, without a modal. Consider making your editor a wide inspector state or a non-modal sheet so the map's bars stay visible. **From Gemini:** a single-screen New Workspace with an optional pre-filled switch key, as the fast path beside your three steps.
- **Coverage, from Astra:** the ledger's precision. Add the validation limits, the "saving a command runs it once" warning before the Events field, the focus-return rules, and a section for the runtime bar panels saying they are unchanged.
- **Craft, from Astra:** a small script and real reflow at narrow widths, and native dialogs with working Esc.

## Feedback for Gemini

**Scores: Cohesion 7 · Central visual 7 · Onboarding 7 · Dialogs 7 · Coverage 6 · Craft 6 · Overall 6**

**What is strongest (others should learn from it)**

- The three-tab information architecture with **Appearance** and **Behaviour** groups in the rail is sound, and the status dots on **Workspace bar** and **Focus highlight** read well.
- The **Visual map / Assignment table** toggle is the best home anyone found for the old Displays table.
- Starter templates on the empty state, and an optional pre-filled switch key inside New Workspace.
- The focus signal simulator (**Normal / Workspace / Leader / Paused**) shows why Focus belongs with Workspaces better than any paragraph does.
- Merging Layout and Spacing removes a real round-trip, and the state switcher on `states-disconnected.html` covers nine strip states in one page.

**Changes needed to reach 8, most important first**

1. **Draw the controls instead of summarising them.** This is the main reason for the Coverage score. Examples:
   - `behaviour.html` → Keys: "Window & bar commands" is a paragraph naming the direction grid and the 13 single commands. Draw the grid and the rows with keycaps and hints. The Workspace keys table shows 3 of 7 Workspaces.
   - `bar.html` → Fine-tune: "Slot width / height / radius" is one read-only line, not three sliders. Four of the five accordions are closed with no page showing them open.
   - Nowhere in the mockups: **Saving… / Changes not saved. / Saving unavailable.**, **Reload**, "Loading Workspaces…", **Ease out / Ease in-out / Linear**, "Duplicate Default to change it.", **Clear this display override**, "Make a Bench first", "Workspace actions run on macOS.", "Events run on macOS", **Not run yet**, `$NIMBLE_FOCUSED_BUNDLE_ID`, "Some windows couldn't come back", "Another app holds some keys / Nimble's keys are off", **Copied / Couldn't copy**, a custom `#rrggbb` swatch, "No connected displays were reported.", the overlay app card, **Use Workspace layout** in the rule editor, and "What each rule means".
   Your README table claims all of these. Either draw them or the table is not accurate.
2. **Split the coverage table into one row per control.** Rows such as "Deep preset sliders & switches (38 fields…)" and the Keys row cannot be checked. Follow the other two studies: one control or state per row, with the exact page.
3. **Keep the map on Bar and Focus.** `bar.html` and `focus.html` replace the Live Desktop Map with their own stage, so the "one system" claim holds only on `workspaces.html`. Keep the map (smaller if needed) and add the bar or window close-up beneath it.
4. **Put the inspector beside the map, and make it complete.** On `workspaces.html` the inspector is a two-card summary under the map with **Full detail** a click away, so actions and keys are not editable from the main view. The brief asks for a visual with an inspector beside it, as in Leader Cuts.
5. **Fix first run.**
   - `first-run.html` opens with the walkthrough dialog already showing, so the empty state is hidden until you close it. The dialog should be closed on load.
   - The rail on the empty state says **Keys · 31 set**, **Workspace bar · On · Default · 2 displays**, **App rules · 6 rules**, **Events · 2 hooks · 1 failed**. A fresh install has none of these.
   - The walkthrough steps sit over a dimmed page and nothing behind them changes. Show the result of each step on the map.
6. **Follow the writing standard.** UI text and headings use "&" 88 times and "—" as punctuation 32 times, plus exclamation marks ("try Code, Web or Mail!"). Page titles are pitches: "Teach the system in five calm steps, without blocking power users", "zero lost Setup controls", "Leader Cuts' beloved Ideas pattern". Write plain labels: **Layout and spacing**, **Displays and widgets**, **Glass**, **Shape**, **Type** (the source names). "px" is used where the app says "pt" (860 px, 2,000 px).
7. **Keep the source's section names and order.** You renamed the six preset sections (**Notch & slots**, **Glass & surface**, **Shape & spacing**, **Typography**) and moved eight fields to a new **Look (Preset)** tab. Renames are "changed", and the table should say so per field.
8. **Give each dialog and state its own page or anchor.** Nine dialogs behind one switcher on `dialogs.html` and nine states behind one switcher cannot be linked from the coverage table or reviewed side by side. Add the missing ones: Suggested keys, Clear keys, Delete focus preset, Rename bar preset, and the stale-file and name-error states.
9. **Smaller craft points.** The window's traffic lights are in colour (the other studies and the earlier Workspaces study use neutral dots). The rail and bar preview clip at the right edge ("S" after Vol 65% on `bar.html`). On `narrow.html`, marker 1 covers the "W" of Workspaces.

**Borrow from the others**

- **Cohesion, from Opus:** the persistent map with a lens beneath it, and the colour card that previews the plate in the bar slot and on a focus ring. Your `workspace-detail.html` Colour card is where that belongs.
- **Central visual, from Opus:** the keys keyboard as a lens tied to the selected Workspace (your key strip on `behaviour.html` is a good start; move it under the map and add **Send and follow**, **Step** and **Windows** views), and the "what runs when you switch" strip for Events. **From Astra:** every bar reading on the preview opens its own widget row, and the line "Selecting a Workspace here does not switch to it".
- **Onboarding, from Opus:** the checklist in the inspector beside the user's own displays, the **Setup n of 5** chip for returning users, and upgrades starting with the first steps ticked. Keep your templates as step 1.
- **Dialogs, from Opus:** `confirmations.html` as a model: every small dialog on one page, each with a caption saying existing, changed or new, including error states. **From Astra:** native dialogs with a stated rule that cancel never applies the draft.
- **Coverage, from Astra:** the ledger's level of detail (limits, validation, focus return, runtime panels). **From Opus:** `states.html`, which draws the map in each state, and the platform differences table.
- **Craft, from Opus:** the plain copy. **From Astra:** real reflow at narrow widths; your `workspaces.html` breaks at 800 px.
