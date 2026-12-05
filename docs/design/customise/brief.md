# Brief: one cohesive "shape your desktop" experience for Nimble

You are one of three designers (GPT-6.2 Astra, Claude Opus 5.5, Gemini 4 Neon) working in parallel on the same brief, each in your own worktree and branch. A Claude Fable 5.2 reviewer will score each design 1–10 and send you feedback in this thread, including ideas borrowed from the other designs. Expect up to two review rounds. The bar to pass is **8/10 or better**.

## The problem

Nimble (a Tauri 2 desktop app; read `AGENTS.md` first) has three pages that all customise the user's desktop, yet feel unrelated:

1. **Workspaces** (`src/nimble/src/live-workspaces/`): a list of Workspaces with an inspector (display preference, per-Mac display, colour, actions when you switch to or leave, keys and links), plus a Setup list (Displays, Layout and animation, Keys, App rules, Spacing, Events) and a management strip (Managing windows, Pause, More).
2. **Focus** (`src/nimble/src/focus/`): the focused-window highlight, with presets (Frame, Aura, Spotlight, Corners, Tag, Flash), Customise and When it shows tabs, and an on/off toggle.
3. **Bar** (`src/nimble/src/bar/`, especially `BarPage.tsx`, `BarSettingsSection.tsx`, `widgets.ts`): the Workspace bar, with read-only and user presets (Duplicate, Rename, Delete) and a long list of segmented controls: Theme, Capsules, Capsules sit, Rail sits, Dividers, Workspaces position, Notch, Current, Top flare and more below the fold, plus widgets and their panels.

Screenshots of all three as they look today are attached to this thread (and at `/Users/kerwincarpede/.t3/userdata/attachments/0fbf71a9-b5be-40f9-bcb7-491f57e56e2f-ab0e6bd4-12a3-41b6-b1d3-559b328d0040.png`, `…-e40611e9-d202-4e53-b1ed-d74a030889d4.png`, `…-b6821926-11ec-46ee-8308-150526bd7ce2.png`). Run the app if you can (`docs/development.md`) to see the rest.

The user's words: "They currently feel disjointed and not cohesive at all, even though they are all around customising the user's workspaces and desktop experience. Some of these deserve to be expressed in dialogues where it makes sense, because I can see how new users would get confused about how they're meant to use Nimble to configure their workspaces. The Leader Cuts page is quite well designed and I think it's fairly intuitive around showing the keyboard and what should be done. It might be good to do something similar around workspaces."

## What to design

A new information architecture and UX for Workspaces, Focus and Bar that:

- **Reads as one system.** A user should understand how Workspaces, the windows in them, the focus highlight and the bar relate. Decide whether they stay as separate tabs, merge, or nest, and justify it.
- **Borrows what works in Leader Cuts** (`src/nimble/src/leader/`: `LeaderPage.tsx`, `KeyboardMap.tsx`, `Inspector.tsx`, `PanelRow.tsx`): a central visual you act on directly (there, a keyboard), with an inspector beside it. Find the Workspaces equivalent, for example a map of displays and the Workspaces on them, a keyboard strip of Workspace keys, or a live bar preview you click to edit.
- **Uses dialogs where they help**: guided creation (a new Workspace, an action, a display assignment, a bar preset), destructive confirmations, and rarely-changed settings that clutter the main view. Don't hide everyday controls in dialogs.
- **Teaches new users** how to set Nimble up: a first-run or empty state that walks through Workspaces → keys → displays → bar → focus, without getting in the way of returning users.
- **Loses no functionality.** Read the source and list every control, state and message on the three pages (including the Setup sub-screens, dialogs, disabled reasons, Windows and Linux fallbacks, and states such as paused, not managing, display disconnected). Every one must have a home in the new design.

Benches and Leader Cuts stay as they are, except where you show how they link in (for example a Workspace `enter` action that runs a Bench).

## Deliverable

A static design study in your worktree at `docs/design/customise/`, following the conventions of the existing studies in `docs/design/workspaces/` (read its `README.md` and a couple of pages first):

- `README.md`: the problem, your idea in a paragraph, the information architecture, a page index, a **coverage table** mapping every current control and state to its new home (marked existing, changed or new), and open questions.
- `index.html` plus one page per screen or dialog, **light and dark** (`*.dark.html`, as in the workspaces study), sharing a `nimble.css` built from the real tokens in `src/nimble/src/App.css`. Make the key flows clickable (tab changes, opening dialogs, a first-run walkthrough). Fixtures only; no network requests, no external scripts or fonts beyond what the existing studies use.
- Include at least: first run / empty state, the main Workspaces view, a Workspace's detail, the Focus view, the Bar view, the creation dialogs, a disconnected-display state, a narrow window, and a note on Windows and Linux differences (the notch and some bar options are macOS-only; check the code).

Follow `docs/standards/design.md` (tokens, type, shape, motion) and `docs/standards/writing.md` (plain UI text, British spelling such as Colour and Customise). Use the glossary in `AGENTS.md` (Workspace, Bench, Leader Cuts).

Render your pages and look at them before you finish; save screenshots under `.playwright-mcp/` in your worktree (never commit that folder).

## Rules

- Work only in your own worktree. Don't touch other worktrees or `/Volumes/data/dev/nimble/main`.
- Design files only: don't change app source in `src/`.
- Commit on your branch when done and after each revision (end commit messages with your usual attribution). Don't push and don't open a PR.
- Finish your turn with: a short summary of the design idea, the absolute path to `index.html`, the absolute path to `README.md`, and anything you couldn't cover.
