import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import type { Platform } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import WorkspacesPage from "./WorkspacesPage";
import type { HookResult, ManagementStatus, NamedWorkspace, WorkspaceSnapshot } from "./api";
import type { TilingSettings } from "./tiling";
import { SAVE_AFTER_MS } from "./SetupControls";

const row = (name: string): NamedWorkspace => ({ name, color: null, display: "", keys: [], benches: [], commands: [], enter: [], leave: [] });
const hisense = { id: "H-1", name: "HISENSE", primary: true, workArea: { x: 0, y: 0, width: 3840, height: 2160 } };
const builtIn = { id: "B-1", name: "Built-in", primary: false, builtIn: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } };

function backend({ tiling = null, status = {}, problem = null, saveError = null, reorderWait, manageError }: {
  tiling?: TilingSettings | null;
  status?: Partial<ManagementStatus>;
  problem?: string | null;
  saveError?: string | null;
  reorderWait?: Promise<void>;
  manageError?: string;
} = {}) {
  let value: WorkspaceSnapshot = {
    folder: "/test/nimble", revision: "r1", upgraded: false, upgradeError: null, problem, notice: null, benches: [],
    workspaces: [row("Code"), row("Web"), row("Mail")], overlay: "OpenWhispr", tiling,
    leaderKeys: [{ name: "Main", key: "Control+Alt+Space" }],
    status: { ownership: "manager", enabled: true, permission: true, workspaceMode: "focus", displays: [hisense, builtIn], ...status },
  };
  let revision = 1;
  const saves: TilingSettings[] = [];
  const manages: string[] = [];
  const hookRuns = vi.fn((): HookResult => ({ at: Date.now(), ok: false, code: 127, message: "sh: sketchybr: command not found" }));
  const calls = mockCommands({
    live_workspace_request: async ({ request }) => {
      switch (request.kind) {
        case "load": return value;
        case "status": return value.status;
        case "edit": {
          expect(request.basedOn).toBe(value.revision);
          const { edit } = request;
          if (edit.kind === "overlay") value = { ...value, overlay: edit.app };
          if (edit.kind === "reorder") {
            await reorderWait;
            const workspaces = [...value.workspaces];
            const from = workspaces.findIndex((workspace) => workspace.name === edit.name);
            workspaces.splice(edit.position, 0, workspaces.splice(from, 1)[0]);
            value = { ...value, workspaces };
          }
          value = { ...value, revision: `r${++revision}` };
          return value;
        }
        case "manage":
          if (manageError) throw manageError;
          value = { ...value, status: { ...value.status, paused: request.action === "pause" } };
          manages.push(JSON.stringify(request.action));
          return value;
        case "runHook": return hookRuns();
        case "recordKeys": return null;
      }
    },
    runtime_request: ({ request }) => {
      if (request.kind !== "saveNamespace") throw new Error(`Unexpected ${request.kind}`);
      if (saveError) throw saveError;
      expect(request.basedOn).toBe(value.revision);
      saves.push(request.value as TilingSettings);
      value = { ...value, tiling: request.value as TilingSettings, revision: `r${++revision}` };
      return { revision: value.revision };
    },
  });
  return { calls, saves, manages, hookRuns, snapshot: () => value };
}

function page(platform: Platform = "macos") {
  return render(<HostContext.Provider value={{ platform, wayland: false }}><WorkspacesPage /></HostContext.Provider>);
}

async function open(setup: RegExp) {
  const list = (await screen.findByRole("heading", { name: "Behaviour" })).closest("section");
  fireEvent.click(within(list as HTMLElement).getByRole("button", { name: setup }));
}

const key = (name: string) => screen.getByRole("button", { name: new RegExp(`^${name}:`) });

describe("Keys", () => {
  beforeEach(() => localStorage.clear());

  it("records, saves and reloads every Workspace's key pair", async () => {
    const { saves, snapshot } = backend();
    const { unmount } = page();
    await open(/^Keys/);
    expect(screen.getByRole("heading", { name: "Keys" })).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Use the suggested keys…" }));
    const dialog = screen.getByRole("dialog", { name: "Suggested keys" });
    expect(within(within(dialog).getByRole("region", { name: "Workspaces" })).getAllByRole("row")).toHaveLength(9);
    const windows = within(within(dialog).getByRole("region", { name: "Windows" }));
    expect(windows.getByRole("rowheader", { name: "Focus left" })).toBeVisible();
    expect(windows.getByRole("row", { name: /Keep the display awake/ })).toHaveTextContent("⌥C");
    fireEvent.click(within(dialog).getByRole("button", { name: "Add 27 keys" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(saves[0].shortcuts?.direct).toMatchObject({
      "Alt+1": "workspace-switch Code", "Alt+Shift+1": "workspace-send-and-follow Code",
      "Alt+2": "workspace-switch Web", "Alt+Shift+2": "workspace-send-and-follow Web",
      "Alt+3": "workspace-switch Mail", "Alt+Shift+3": "workspace-send-and-follow Mail",
      "Alt+Comma": "workspace-previous --no-wrap", "Alt+Period": "workspace-next --no-wrap", "Alt+Tab": "workspace-back",
      "Alt+H": "focus left", "Alt+Shift+L": "move right", "Alt+Slash": "toggle-layout", "Alt+Minus": "resize shrink",
      "Alt+C": "toggle-display-awake",
    });
    expect(Object.keys(saves[0].shortcuts?.direct ?? {})).toHaveLength(27);
    expect(await screen.findByRole("button", { name: "Keep the display awake: ⌥C. Press to record a new key." })).toBeVisible();
    expect(screen.getByRole("button", { name: /^Show or hide Nimble: ⌥`\. Press/ })).toBeVisible();
    expect(await screen.findByRole("button", { name: "Switch to Mail: ⌥3. Press to record a new key." })).toBeVisible();

    fireEvent.click(key("Switch to Web"));
    fireEvent.keyDown(key("Switch to Web"), { key: "Alt", code: "AltLeft", altKey: true });
    expect(key("Switch to Web")).toHaveTextContent("⌥…");
    fireEvent.keyDown(key("Switch to Web"), { key: "w", code: "KeyW", altKey: true });
    await waitFor(() => expect(saves).toHaveLength(2));
    expect(saves[1].shortcuts?.direct?.["Alt+W"]).toBe("workspace-switch Web");
    expect(saves[1].shortcuts?.direct).not.toHaveProperty("Alt+2");
    unmount();
    expect(snapshot().tiling?.shortcuts?.direct?.["Alt+W"]).toBe("workspace-switch Web");
    page();
    await open(/^Keys/);
    expect(key("Switch to Web")).toHaveTextContent("⌥W");
    expect(key("Send window to Mail and follow")).toHaveTextContent("⌥⇧3");
    expect(key("Next Workspace")).toHaveTextContent("⌥.");
  });

  it("names a clash, moves the key only when asked and refuses reserved keys", async () => {
    const { saves, calls } = backend({ tiling: { shortcuts: { direct: { "Alt+J": "focus left", "Alt+4": "workspace-switch Code" } } } });
    page();
    await open(/^Keys/);
    const code = key("Switch to Code");
    const recordKeys = () => calls.filter((call) => JSON.stringify(call.payload).includes("recordKeys")).map((call) => JSON.stringify(call.payload).includes('"recording":true'));
    fireEvent.click(code);
    expect(recordKeys()).toEqual([true]);
    fireEvent.keyDown(code, { key: "j", code: "KeyJ", altKey: true });
    expect(screen.getByText("⌥J already focuses the window to the left.")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Keep ⌥4" }));
    expect(saves).toHaveLength(0);
    expect(recordKeys().slice(-1)).toEqual([false]);

    fireEvent.click(code);
    fireEvent.keyDown(code, { key: "j", code: "KeyJ", altKey: true });
    fireEvent.click(screen.getByRole("button", { name: "Use it here" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].shortcuts?.direct).toEqual({ "Alt+J": "workspace-switch Code" });

    const web = key("Switch to Web");
    fireEvent.click(web);
    fireEvent.keyDown(web, { key: "Tab", code: "Tab", metaKey: true });
    expect(screen.getByRole("alert")).toHaveTextContent("macOS keeps ⌘ Tab. Pick another.");
    fireEvent.click(web);
    fireEvent.keyDown(web, { key: " ", code: "Space", ctrlKey: true, altKey: true });
    expect(screen.getByText(/The Main Leader Cut opens with this key/)).toBeVisible();
    fireEvent.click(web);
    fireEvent.keyDown(web, { key: "Escape", code: "Escape" });
    expect(saves).toHaveLength(1);
    fireEvent.keyDown(await screen.findByRole("button", { name: /^Switch to Code: ⌥J/ }), { key: "Backspace", code: "Backspace" });
    await waitFor(() => expect(saves).toHaveLength(2));
    expect(saves[1].shortcuts?.direct).toEqual({});
  });

  it("stops listening before the manager takes its keys back, and lets go when it closes", async () => {
    const { calls } = backend();
    const { unmount } = page();
    await open(/^Keys/);
    const recordKeys = () => calls.filter((call) => JSON.stringify(call.payload).includes("recordKeys")).map((call) => JSON.stringify(call.payload).includes('"recording":true'));
    vi.useFakeTimers();
    try {
      const web = key("Switch to Web");
      fireEvent.click(web);
      act(() => vi.advanceTimersByTime(10_000));
      fireEvent.keyDown(web, { key: "Alt", code: "AltLeft", altKey: true });
      expect(recordKeys()).toEqual([true, true]);
      act(() => vi.advanceTimersByTime(10_000));
      expect(key("Switch to Web")).toHaveTextContent("⌥…");
      act(() => vi.advanceTimersByTime(4_000));
      expect(recordKeys()).toEqual([true, true, false]);
      expect(screen.getByText(/Stopped listening/)).toBeVisible();
      fireEvent.click(key("Switch to Web"));
      expect(recordKeys()).toEqual([true, true, false, true]);
    } finally {
      vi.useRealTimers();
    }
    unmount();
    expect(recordKeys()).toEqual([true, true, false, true, false]);
  });

  it("enables At the ends once Previous or Next has a key", async () => {
    const { saves } = backend({ tiling: { shortcuts: { direct: { "Alt+B": "workspace-back" } } } });
    page();
    await open(/^Keys/);
    const wrap = screen.getByRole("radio", { name: "Wrap around" });
    expect(wrap).toBeDisabled();
    expect(screen.getByRole("radio", { name: "Stop" })).toBeDisabled();
    expect(screen.getByText("Set a Previous or Next key first.")).toBeVisible();
    fireEvent.click(wrap);
    expect(saves).toHaveLength(0);

    const previous = key("Previous Workspace");
    fireEvent.click(previous);
    fireEvent.keyDown(previous, { key: "p", code: "KeyP", altKey: true });
    await waitFor(() => expect(wrap).toBeEnabled());
    expect(saves[0].shortcuts?.direct?.["Alt+P"]).toBe("workspace-previous --no-wrap");
  });

  it("switches previous and next between stopping and wrapping, and shows an OS refusal", async () => {
    const { saves } = backend({
      tiling: { shortcuts: { direct: { "Alt+Period": "workspace-next --no-wrap", "Alt+7": "workspace-switch Mail" } } },
      status: { shortcutError: "Cannot register alt+Digit7: HotKey already registered" },
    });
    page();
    await open(/^Keys/);
    expect(screen.getByText("Another app holds this key")).toBeVisible();
    expect(screen.getByText("Stop · ⌥. on Mail does nothing")).toBeVisible();
    fireEvent.click(screen.getByRole("radio", { name: "Wrap around" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].shortcuts?.direct?.["Alt+Period"]).toBe("workspace-next");
    expect(await screen.findByText("Wrap around · ⌥. on Mail goes to Code")).toBeVisible();
  });

  it("renumbers digit keys to the list order", async () => {
    const { saves } = backend({ tiling: { shortcuts: { direct: { "Alt+3": "workspace-switch Code", "Alt+1": "workspace-switch Mail" } } } });
    page();
    await open(/^Keys/);
    fireEvent.click(screen.getByRole("button", { name: "Match digit keys to the order" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].shortcuts?.direct).toEqual({ "Alt+1": "workspace-switch Code", "Alt+3": "workspace-switch Mail" });
  });

  it("records a key from anywhere in the window, as WebKit doesn't focus a clicked button", async () => {
    const { saves } = backend();
    page();
    await open(/^Keys/);
    fireEvent.click(key("Focus left"));
    expect(key("Focus left")).toHaveTextContent("Press keys…");
    fireEvent.keyDown(window, { key: "y", code: "KeyY", altKey: true });
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].shortcuts?.direct).toEqual({ "Alt+Y": "focus left" });
    expect(await screen.findByRole("button", { name: "Focus left: ⌥Y. Press to record a new key." })).toBeVisible();

    fireEvent.click(key("Tiles or Accordion"));
    fireEvent.pointerDown(document.body);
    expect(key("Tiles or Accordion")).toHaveTextContent("—");
    fireEvent.keyDown(window, { key: "t", code: "KeyT", altKey: true });
    expect(saves).toHaveLength(1);
  });

  it("says keys are kept for the Mac elsewhere", async () => {
    backend({ status: { ownership: "unsupported" } });
    page("windows");
    await open(/^Keys/);
    expect(screen.getByText(/Saved here and used on your Mac/)).toBeVisible();
    expect(screen.getByText("Window management is available on macOS")).toBeVisible();
  });
});

describe("Spacing", () => {
  it("links and splits gaps, previews a display and keeps per-display rows", async () => {
    const { saves } = backend({ tiling: { inner: 8, outer: 10, displays: [{ name: "SAMSUNG", outer: { top: 680 } }] } });
    page();
    await open(/^Layout and spacing/);
    const preview = screen.getByRole("img", { name: /HISENSE with gaps: 8 side by side, 8 stacked, 10 top/ });
    for (const edge of ["top", "bottom", "left", "right"]) {
      expect(within(preview).getByText(`10 ${edge}`)).toBeVisible();
    }
    expect(screen.getByText("Not connected · kept for when it is")).toBeVisible();
    expect(screen.getByText("680 top")).toBeVisible();
    expect(screen.getAllByText("8 between · 10 around the edge")).toHaveLength(2);

    fireEvent.click(screen.getByRole("switch", { name: "Same both ways" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].inner).toEqual({ horizontal: 8, vertical: 8 });
    const stacked = await screen.findByLabelText("Stacked");
    fireEvent.change(stacked, { target: { value: "12" } });
    fireEvent.keyDown(stacked, { key: "Enter" });
    await waitFor(() => expect(saves).toHaveLength(2));
    expect(saves[1].inner).toEqual({ horizontal: 8, vertical: 12 });

    fireEvent.click(screen.getByRole("switch", { name: "Own spacing for HISENSE" }));
    await waitFor(() => expect(saves).toHaveLength(3));
    expect(saves[2].displays).toEqual([{ name: "SAMSUNG", outer: { top: 680 } }, { name: "HISENSE" }]);
    const top = await screen.findByLabelText("HISENSE Top");
    expect(top).toHaveAttribute("placeholder", "10");
    fireEvent.change(top, { target: { value: "50" } });
    fireEvent.blur(top);
    await waitFor(() => expect(saves).toHaveLength(4));
    expect(saves[3].displays?.[1]).toEqual({ name: "HISENSE", outer: { top: 50 } });
    expect(await screen.findByRole("img", { name: /HISENSE with gaps: 8 side by side, 12 stacked, 50 top/ })).toBeVisible();

    const cleared = screen.getByLabelText("HISENSE Top");
    fireEvent.change(cleared, { target: { value: "" } });
    fireEvent.blur(cleared);
    await waitFor(() => expect(saves).toHaveLength(5));
    expect(saves[4].displays?.[1]).toEqual({ name: "HISENSE" });
    fireEvent.click(screen.getByRole("button", { name: "Remove SAMSUNG spacing" }));
    await waitFor(() => expect(saves).toHaveLength(6));
    expect(saves[5].displays).toEqual([{ name: "HISENSE" }]);
    fireEvent.click(screen.getByRole("switch", { name: "Own spacing for HISENSE" }));
    await waitFor(() => expect(saves).toHaveLength(7));
    expect(saves[6].displays).toEqual([]);
  });

  it("shows the bar reservation on the chosen display without adding it to the gaps", async () => {
    backend({
      tiling: { outer: 10 },
      status: { displays: [hisense, { ...builtIn,
        workArea: { x: -1512, y: 24, width: 1512, height: 945 },
        availableArea: { x: -1464, y: 32, width: 1464, height: 937 },
      }] },
    });
    page();
    await open(/^Layout and spacing/);
    expect(screen.queryByRole("img", { name: /Workspace bar space reserved/ })).not.toBeInTheDocument();
    fireEvent.change(screen.getByRole("combobox", { name: "Preview display" }), { target: { value: "B-1" } });
    const preview = screen.getByRole("img", { name: /Built-in with gaps:.*Workspace bar space reserved/ });
    expect(within(preview).getByText("10 left")).toBeVisible();
    expect(within(preview).getByText("10 top")).toBeVisible();
    const firstTile = preview.querySelector(".ws-preview-tile");
    expect(firstTile).toHaveAttribute("x", "58");
    expect(firstTile).toHaveAttribute("y", "18");
  });

  it("shows macOS bottom space separately from the configured gap", async () => {
    const { saves } = backend({
      tiling: { outer: { bottom: 8 } },
      status: { displays: [hisense, { ...builtIn, systemBottomInset: 63 }] },
    });
    page();
    await open(/^Layout and spacing/);
    expect(screen.queryByText(/macOS reserves 63 pt below the usable area/)).not.toBeInTheDocument();
    fireEvent.change(screen.getByRole("combobox", { name: "Preview display" }), { target: { value: "B-1" } });
    const preview = screen.getByRole("img", { name: /Built-in with gaps:.*macOS reserves 63 pt at the bottom/ });
    expect(within(preview).getByText("8 bottom")).toBeVisible();
    expect(preview.querySelector("svg")).toHaveAttribute("viewBox", "0 0 1512 1008");
    expect(screen.getByText("Automatically hide and show the Dock")).toBeVisible();
    expect(saves).toHaveLength(0);
  });

  it("saves a value the stepper changed without leaving the field", async () => {
    const { saves } = backend({ tiling: { outer: { top: 40, bottom: 16, left: 16, right: 16 } } });
    page();
    await open(/^Layout and spacing/);
    vi.useFakeTimers();
    try {
      const left = screen.getByLabelText("Left");
      fireEvent.change(left, { target: { value: "17" } });
      fireEvent.change(left, { target: { value: "18" } });
      act(() => vi.advanceTimersByTime(SAVE_AFTER_MS - 1));
      expect(saves).toHaveLength(0);
      act(() => vi.advanceTimersByTime(1));
    } finally {
      vi.useRealTimers();
    }
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].outer).toEqual({ top: 40, bottom: 16, left: 18, right: 16 });
    fireEvent.blur(screen.getByLabelText("Left"));
    expect(saves).toHaveLength(1);
  });

  it("previews Accordion as overlapping windows and says the gaps between windows don't apply", async () => {
    backend({ tiling: { layout: "accordion", accordionPadding: 30, outer: 16 } });
    page();
    await open(/^Layout and spacing/);
    expect(screen.getByRole("img", { name: /HISENSE with gaps: Accordion, 30 offset, 16 top/ })).toBeVisible();
    expect(screen.getByText(/Your layout is Accordion: windows overlap/)).toBeVisible();
    expect(screen.getByText("Used by Tiles. Accordion overlaps windows by the offset below instead.")).toBeVisible();
  });

  it("explains rejected numbers and clears the error when corrected", async () => {
    const { saves } = backend();
    page();
    await open(/^Layout and spacing/);
    const offset = screen.getByRole("spinbutton", { name: "Accordion offset" });
    fireEvent.change(offset, { target: { value: "12.5" } });
    fireEvent.keyDown(offset, { key: "Enter" });
    expect(offset).toHaveAttribute("aria-invalid", "true");
    expect(offset).toHaveAccessibleDescription("Enter a whole number from 0 to 5000.");
    expect(saves).toHaveLength(0);

    fireEvent.change(offset, { target: { value: "5001" } });
    fireEvent.blur(offset);
    expect(screen.getByText("Enter a whole number from 0 to 5000.")).toBeVisible();
    expect(saves).toHaveLength(0);

    fireEvent.change(offset, { target: { value: "12" } });
    fireEvent.blur(offset);
    await waitFor(() => expect(saves[0]).toMatchObject({ accordionPadding: 12 }));
    expect(offset).not.toHaveAttribute("aria-invalid");
    expect(screen.queryByText("Enter a whole number from 0 to 5000.")).toBeNull();
  });

  it("edits each edge and is read-only while tiling.toml has a problem", async () => {
    const { saves } = backend({ tiling: { outer: { top: 50, bottom: 10, left: 10, right: 10 } } });
    const { unmount } = page();
    await open(/^Layout and spacing/);
    const left = screen.getByLabelText("Left");
    fireEvent.change(left, { target: { value: "4" } });
    fireEvent.keyDown(left, { key: "Enter" });
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].outer).toEqual({ top: 50, bottom: 10, left: 4, right: 10 });
    unmount();

    backend({ problem: "tiling.toml line 3 isn't valid." });
    page();
    await open(/^Layout and spacing/);
    expect(screen.getByRole("spinbutton", { name: "Around the edge" })).toBeDisabled();
  });
});

describe("Events", () => {
  it("shows a different example for each empty Event command", async () => {
    backend();
    page();
    await open(/^Events/);
    const workspace = within(screen.getByRole("region", { name: "When the focused Workspace changes" }));
    const focus = within(screen.getByRole("region", { name: "When another window takes focus" }));
    expect(workspace.getByRole("textbox", { name: "Command" })).toHaveAttribute("placeholder", "sketchybar --trigger nimble_workspace_change");
    expect(focus.getByRole("textbox", { name: "Command" })).toHaveAttribute("placeholder", "sketchybar --trigger nimble_front_app_change");
  });

  it("saves a hook on Enter, inserts variables, runs it now and shows a failure", async () => {
    const { saves, hookRuns, calls } = backend({
      tiling: { hooks: { focusChanged: "sketchybr --trigger front_app_switched" } },
      status: { hooks: { focusChanged: { at: Date.now() - 2000, ok: false, code: 127, message: "sh: sketchybr: command not found" } } },
    });
    page();
    await open(/^Events/);
    const focus = within(screen.getByRole("region", { name: "When another window takes focus" }));
    expect(focus.getByText(/Failed · exit 127/)).toBeVisible();
    const output = focus.getByText("sh: sketchybr: command not found");
    expect(output).toBeVisible();
    expect(output.closest(".notice")).toHaveClass("bad");

    const workspace = within(screen.getByRole("region", { name: "When the focused Workspace changes" }));
    expect(workspace.getByText("Not run yet")).toBeVisible();
    const command = workspace.getByRole("textbox", { name: "Command" });
    fireEvent.change(command, { target: { value: "sketchybar --trigger nimble FOCUSED=" } });
    fireEvent.click(workspace.getByRole("button", { name: "Insert $NIMBLE_FOCUSED_WORKSPACE" }));
    expect(command).toHaveValue("sketchybar --trigger nimble FOCUSED=\"$NIMBLE_FOCUSED_WORKSPACE\"");
    fireEvent.keyDown(command, { key: "Enter" });
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].hooks).toEqual({
      focusChanged: "sketchybr --trigger front_app_switched",
      deskChanged: "sketchybar --trigger nimble FOCUSED=\"$NIMBLE_FOCUSED_WORKSPACE\"",
    });

    const fix = focus.getByRole("textbox", { name: "Command" });
    fireEvent.change(fix, { target: { value: "sketchybar --trigger front_app_switched" } });
    fireEvent.blur(fix);
    fireEvent.click(focus.getByRole("button", { name: "Run now" }));
    await waitFor(() => expect(hookRuns).toHaveBeenCalledTimes(1));
    expect(saves).toHaveLength(2);
    expect(calls.find((call) => JSON.stringify(call.payload).includes("runHook"))?.payload).toMatchObject({ request: { hook: "focusChanged", saved: true } });
    expect(saves[1].hooks?.focusChanged).toBe("sketchybar --trigger front_app_switched");

    fireEvent.click(workspace.getByRole("button", { name: "Clear" }));
    await waitFor(() => expect(saves).toHaveLength(3));
    expect(saves[2].hooks).toEqual({ focusChanged: "sketchybar --trigger front_app_switched" });

    const actions = within(screen.getByRole("region", { name: "Workspace actions" }));
    expect(actions.getAllByText("· No actions")).toHaveLength(3);
    fireEvent.click(actions.getByRole("button", { name: "Mail" }));
    expect(await screen.findByRole("button", { name: "Rename Mail" })).toBeVisible();
  });

  it("runs only on macOS", async () => {
    backend({ tiling: { hooks: { focusChanged: "echo hi" } } });
    page("linux");
    await open(/^Events/);
    expect(screen.getByText(/Events run on macOS/)).toBeVisible();
    expect(screen.getAllByRole("button", { name: "Run now" })[1]).toBeDisabled();
  });

  it("can't run hooks on Windows and shows a save that lost a race", async () => {
    backend({ saveError: "tiling.toml changed on disk. Reload before saving." });
    page("windows");
    await open(/^Events/);
    expect(screen.getByText(/Commands saved here are kept for your Mac/)).toBeVisible();
    const command = screen.getAllByRole("textbox", { name: "Command" })[0];
    fireEvent.change(command, { target: { value: "echo hi" } });
    expect(screen.getAllByRole("button", { name: "Run now" })[0]).toBeDisabled();
    fireEvent.keyDown(command, { key: "Enter" });
    expect(await screen.findByText(/changed on disk/)).toBeVisible();
    expect(screen.getByText("Changes not saved.")).toBeVisible();
  });
});

describe("Layout", () => {
  it("saves the layout and has no switching choice", async () => {
    const { saves } = backend({
      tiling: { shortcuts: { direct: { "Alt+T": "toggle-layout", "Alt+X": "toggle-float" } }, float: [{ appName: "Rider" }] },
    });
    page();
    await open(/^Layout/);
    expect(screen.getByText(/switches the focused group between the two until management restarts/)).toBeVisible();
    expect(screen.getByText("Floats · 1")).toBeVisible();
    expect(screen.getByText("OpenWhispr follows focus instead")).toBeVisible();
    expect(screen.queryByRole("region", { name: "Switching" })).toBeNull();
    expect(screen.queryByRole("radio", { name: /Isolated/ })).toBeNull();
    expect(screen.getByRole("heading", { name: "Default Layout" })).toBeVisible();
    expect(screen.getByRole("radio", { name: "Zones" })).toBeDisabled();
    fireEvent.click(screen.getByRole("radio", { name: /Accordion/ }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].layout).toBe("accordion");
    // Spacing sits below Layout on the same page, so the offset is already there.
    expect(screen.getByRole("spinbutton", { name: "Accordion offset" })).toBeInTheDocument();
    fireEvent.click(await screen.findByRole("button", { name: "Edit in Spacing" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Accordion offset" })).toHaveFocus());
    const offset = await screen.findByRole("spinbutton", { name: "Accordion offset" });
    fireEvent.change(offset, { target: { value: "40" } });
    fireEvent.blur(offset);
    await waitFor(() => expect(saves).toHaveLength(2));
    expect(saves[1]).toMatchObject({ layout: "accordion", accordionPadding: 40 });
    await open(/^Layout/);
    expect(screen.getByText(/Accordion offset · 40 pt/)).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Floats · 1" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "App rules" })).toHaveFocus());
  });

  it("saves the retile animation", async () => {
    const { saves } = backend({});
    page();
    await open(/^Layout and spacing/);
    expect(screen.getByRole("heading", { name: "Layout and spacing" })).toBeVisible();
    expect(screen.queryByRole("spinbutton", { name: "Duration" })).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Animate retiling" }));
    await waitFor(() => expect(saves).toHaveLength(1));
    expect(saves[0].animation).toEqual({ retile: true });
    const duration = await screen.findByRole("spinbutton", { name: "Duration" });
    expect(duration).toHaveValue(180);
    fireEvent.change(duration, { target: { value: "300" } });
    fireEvent.blur(duration);
    await waitFor(() => expect(saves).toHaveLength(2));
    expect(saves[1].animation).toEqual({ retile: true, duration: 300 });
    fireEvent.change(duration, { target: { value: "501" } });
    fireEvent.blur(duration);
    expect(await screen.findByText("Enter a whole number from 0 to 500.")).toBeVisible();
    fireEvent.click(screen.getByRole("radio", { name: /Linear/ }));
    await waitFor(() => expect(saves).toHaveLength(3));
    expect(saves[2].animation).toEqual({ retile: true, duration: 300, easing: "linear" });
  });

  it("applies queued overlay changes after a Workspace reorder", async () => {
    let finishReorder = () => {};
    const reorderWait = new Promise<void>((resolve) => { finishReorder = resolve; });
    const { calls, snapshot } = backend({ reorderWait });
    page();
    const list = await screen.findByRole("listbox", { name: "Workspaces" });
    const edits = () => calls.filter((call) => JSON.stringify(call.payload).includes('"kind":"edit"'));
    fireEvent.keyDown(list, { key: "ArrowDown", altKey: true });
    await waitFor(() => expect(edits()).toHaveLength(1));

    await open(/^App rules/);
    const overlay = within(screen.getByRole("region", { name: "Overlay app" }));
    fireEvent.click(overlay.getByRole("button", { name: "Turn off" }));
    expect(edits()).toHaveLength(1);

    finishReorder();
    expect(await screen.findByText("No overlay app")).toBeInTheDocument();
    expect(snapshot()).toMatchObject({ overlay: "", revision: "r3" });
    expect(screen.queryByRole("option", { selected: true })).toBeNull();
  });
});

describe("Management strip", () => {
  it.each(["switch", "recover", "pause"] as const)("does not report a failed %s as an unsaved change", async (action) => {
    backend({ manageError: "Window action failed" });
    page();
    fireEvent.click(await screen.findByRole("option", { name: /Code/ }));
    await screen.findByRole("button", { name: "Switch to" });
    if (action === "recover") {
      fireEvent.click(screen.getByRole("button", { name: "More window management actions" }));
      fireEvent.click(screen.getByRole("menuitem", { name: "Bring all windows back" }));
    } else {
      fireEvent.click(screen.getByRole("button", { name: action === "switch" ? "Switch to" : "Pause" }));
    }
    expect(await screen.findByText("Window action failed")).toBeVisible();
    expect(screen.getByText("Changes save as you go.")).toBeVisible();
    expect(screen.queryByText("Changes not saved.")).not.toBeInTheDocument();
  });

  it("keeps an earlier save failure after a management action", async () => {
    const { manages } = backend({ saveError: "Could not save tiling.toml" });
    page();
    await open(/^Events/);
    const command = screen.getAllByRole("textbox", { name: "Command" })[0];
    fireEvent.change(command, { target: { value: "echo hi" } });
    fireEvent.keyDown(command, { key: "Enter" });
    expect(await screen.findByText("Changes not saved.")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Pause" }));
    await waitFor(() => expect(manages).toEqual([JSON.stringify("pause")]));
    await waitFor(() => expect(screen.getByRole("button", { name: "Resume" })).toBeEnabled());
    expect(screen.getByText("Changes not saved.")).toBeVisible();
    expect(screen.getByText("Could not save tiling.toml")).toBeVisible();
  });

  it("names each state and offers one safe next step", async () => {
    const { calls } = backend({ status: { workspaceMode: "recoveryPending", recoveryError: null } });
    const { unmount } = page();
    expect(await screen.findByText("Waiting for windows to come back")).toBeVisible();
    fireEvent.click(within(screen.getByRole("region", { name: "Window management" })).getByRole("button", { name: "Bring all windows back" }));
    await waitFor(() => expect(calls.some((call) => JSON.stringify(call.payload).includes('"action":"recover"'))).toBe(true));
    unmount();

    backend({ status: { ownership: "permissionRequired", permission: false, enabled: false } });
    const permission = page();
    expect(await screen.findByText("Needs Accessibility access")).toBeVisible();
    expect(screen.getByRole("button", { name: "Open permissions" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Turn on" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Turn on" })).toHaveAccessibleDescription(/macOS must allow Nimble to move windows/);
    permission.unmount();

    backend({ status: { ownership: "disabled", enabled: false, permission: false } });
    const off = page();
    expect(await screen.findByText("Needs Accessibility access")).toBeVisible();
    expect(screen.getByRole("button", { name: "Turn on" })).toBeDisabled();
    off.unmount();

    backend({ status: { ownership: "conflict", conflict: "AeroSpace" } });
    const conflict = page();
    expect(await screen.findByText("AeroSpace is managing windows")).toBeVisible();
    expect(screen.getByRole("button", { name: "Check again" })).toBeVisible();
    conflict.unmount();

    backend({ status: { workspaceMode: "focus", workspaceFallbackReason: "A window on an inactive Workspace came back into view." } });
    const fallback = page();
    expect(await screen.findByText("A window on an inactive Workspace came back into view.")).toBeVisible();
    fallback.unmount();

    backend({ status: { shortcutError: "Cannot register alt+Digit7: taken" } });
    page();
    expect(await screen.findByText(/Another app holds some keys. Nimble’s other keys still work./)).toBeVisible();
    fireEvent.click(screen.getAllByRole("button", { name: "Keys" })[0]);
    expect(await screen.findByRole("heading", { name: "Keys" })).toBeVisible();
  });

  it("shows the failed key action without a registration warning", async () => {
    backend({ status: { keyActionError: "Unknown Workspace." } });
    page();
    expect(await screen.findByRole("alert")).toHaveTextContent("Key action failed. Unknown Workspace.");
    expect(screen.queryByText(/Nimble’s keys are off/)).not.toBeInTheDocument();
  });

  it("asks before restoring positions", async () => {
    const { calls } = backend();
    page();
    await screen.findByText("Managing windows");
    fireEvent.click(screen.getByRole("button", { name: "More window management actions" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Restore positions…" }));
    expect(screen.getByRole("dialog", { name: "Restore positions?" })).toBeVisible();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Restore and turn off" })));
    expect(calls.some((call) => JSON.stringify(call.payload).includes('"action":"restore"'))).toBe(true);
  });
});
