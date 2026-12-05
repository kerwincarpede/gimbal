# Customise design studies

Three design studies for one Customise experience that brings together Workspaces, the Workspace bar and the focus highlight. Each study redesigns the three pages so they read as one system. Each has a central visual you work on, like the keyboard in Leader Cuts, dialogs where they help, a first run for new users and a coverage table, so no control is lost.

Three models worked on the same [brief](brief.md) in parallel. Claude Fable 5.2 scored them, and each designer revised their study once from that [review](fable-review/round-1.md). The second review was stopped before it finished, so the revised studies have no scores yet.

**The design to build is [final](final/README.md):** the Opus study with Gemini's left navigation and Astra's display map, revised from the owner's review, with the implementation plan.

Open a study's `index.html` in a browser. Each study has light and dark pages and its own README with its information architecture and coverage table. All values are fixtures; nothing reads the machine.

| Study | Model | Round 1 score | Idea |
| --- | --- | --- | --- |
| [claude-opus-5.5](claude-opus-5.5/index.html) | Claude Opus 5.5 | 8 | One page with a desktop map that stays put. The list on the left and the inspector on the right change with your selection. Below the map, a lens shows the keys keyboard, the bar at real size, the focused window or what runs when you switch. |
| [gpt-6.2-astra](gpt-6.2-astra/index.html) | GPT-6.2 Astra | 7 | One interactive display map where every part opens its own inspector: each display, window, bar and bar reading. It has the most detailed coverage table. |
| [gemini-4-neon](gemini-4-neon/index.html) | Gemini 4 Neon | 6 | A desktop map with a switch between the map and an assignment table, starter templates for first run, and a focus highlight preview for each state. |

## Strongest ideas from round 1

- **Cohesion:** Opus's persistent map, with one list and one inspector for every part.
- **Central visual:** Opus's lens under the map. Astra's separately clickable displays, windows, bar and readings, and the line "Selecting a Workspace here does not switch to it". Gemini's **Visual map / Assignment table** toggle.
- **Onboarding:** Opus's checklist beside your own displays and the **Setup n of 5** chip. Gemini's starter templates.
- **Dialogs:** Opus's guided New Workspace and one page of small dialogs with their error states. Gemini's optional switch key in New Workspace. Astra keeps bar appearance inline beside its preview.
- **Coverage:** Astra's ledger. Opus draws the most states.

## Notes

- The studies are revision 2. Opus at `0a717b4`, Astra at `9903f63` and Gemini at `b5ea862` were consolidated here, and their branches were removed.
- Three Opus pages link to `../../workspaces/`, the earlier Workspaces study, which #191 removed from `main`. Those links are dead.
- Astra's pages are generated: run `python3 docs/design/customise/gpt-6.2-astra/build.py` from the repository root to rebuild them.
