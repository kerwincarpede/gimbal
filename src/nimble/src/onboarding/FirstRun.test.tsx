import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext, type Host } from "../app/platform";
import type { View } from "../app/Toolbar";
import type { LeaderRequest } from "../leader/api";
import type { Leader, LeaderConfig, LeaderStatus } from "../leader/types";
import { LeadersContext, useLeaderStore } from "../leader/useLeaders";
import type { Permissions } from "../runtime/types";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { WorkspaceConfig, WorkspaceSnapshot } from "../workspace/api";
import { WorkspacesContext, useWorkspaceStore } from "../workspace/useWorkspaces";
import { SETUP_DISMISSED_KEY, setupDismissed } from "./dismissed";
import FirstRun from "./FirstRun";

const MAC: Host = { platform: "macos", wayland: false };

const STATUS: LeaderStatus = {
  defaultTrigger: null,
  error: null,
  suggestions: ["Control+Alt+Space"],
  nativeInput: true,
  portal: { state: "notUsed" },
};

function snapshot(config: WorkspaceConfig, revision = "w1"): WorkspaceSnapshot {
  return { folder: "/config", revision, recoveredFrom: null, config, profileErrors: {} };
}

interface Options {
  leaders?: Leader[];
  status?: Partial<LeaderStatus>;
  permissions?: Permissions;
  /** Throws to make a leader save fail. */
  saveConfig?: (request: Extract<LeaderRequest, { kind: "saveConfig" }>) => void;
  recordTrigger?: () => void;
  openPermission?: () => void;
  /** Throws to make a permission check fail. */
  checkPermissions?: () => void;
  loadFails?: boolean;
}

/** The backend first run talks to: leaders, workspaces, permissions and displays. */
function backend(options: Options = {}) {
  let permissions: Permissions = options.permissions ?? { accessibility: "allowed", inputMonitoring: "needed" };
  let leaderRevision = 1;
  let workspaces = snapshot({ profiles: [] });
  const calls = mockCommands({
    leader_request: ({ request }) => {
      switch (request.kind) {
        case "load":
          if (options.loadFails) throw new Error("No configuration");
          return { config: { leaders: options.leaders ?? [] }, revision: "r1", recoveredFrom: null };
        case "status":
          return { ...STATUS, ...options.status };
        case "saveConfig":
          options.saveConfig?.(request);
          leaderRevision += 1;
          return { revision: `r${leaderRevision}` };
        case "recordTrigger":
          options.recordTrigger?.();
          return null;
        case "open":
          return null;
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
    runtime_request: ({ request }) => {
      if (request.kind === "permissions") {
        options.checkPermissions?.();
        return permissions;
      }
      if (request.kind === "openPermission") {
        options.openPermission?.();
        permissions = { ...permissions, [request.which]: "allowed" };
        return null;
      }
      if (request.kind === "revision") return "r1";
      throw new Error(`Unexpected ${request.kind}`);
    },
    workspace_request: ({ request }) => {
      switch (request.kind) {
        case "displays":
          return { platform: "macos", displays: [], wayland: false, unavailable: null };
        case "load":
          return workspaces;
        case "save":
          workspaces = snapshot(request.config, "w2");
          return workspaces;
        case "openWindows":
          return { available: false, reason: "Capture needs Accessibility.", displays: [], windows: [] };
        case "checkApps":
          return request.apps.map(() => true);
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
  });
  return calls;
}

function Harness({ onDone }: { onDone: (next: View) => void }) {
  const leaders = useLeaderStore();
  const workspaces = useWorkspaceStore();
  return (
    <WorkspacesContext.Provider value={workspaces}>
      <LeadersContext.Provider value={leaders}>
        <FirstRun onDone={onDone} />
      </LeadersContext.Provider>
    </WorkspacesContext.Provider>
  );
}

async function show(host: Host = MAC) {
  const onDone = vi.fn<(next: View) => void>();
  render(
    <HostContext.Provider value={host}>
      <Harness onDone={onDone} />
    </HostContext.Provider>,
  );
  await act(async () => {});
  return onDone;
}

const sheet = () => screen.getByRole("dialog", { name: "Set up Nimble" });
const rail = (text: string) => screen.getByLabelText(text);
const requests = (calls: CommandCall[], kind: string) =>
  calls.map((call) => (call.payload as { request?: { kind: string } } | undefined)?.request).filter((request) => request?.kind === kind);
const savedConfigs = (calls: CommandCall[]) =>
  requests(calls, "saveConfig").map((request) => request as Extract<LeaderRequest, { kind: "saveConfig" }>);

function next(name: RegExp | string = "Continue") {
  fireEvent.click(within(sheet()).getByRole("button", { name }));
}

describe("FirstRun", () => {
  beforeEach(() => localStorage.clear());

  it("walks through every step and saves the chosen main leader", async () => {
    const calls = backend();
    const onDone = await show();
    expect(rail("Step 1 of 5: Welcome")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Welcome to Nimble" })).toBeInTheDocument();
    expect(within(sheet()).queryByRole("button", { name: "Back" })).not.toBeInTheDocument();

    next("Get started");
    expect(rail("Step 2 of 5: Permissions")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Two permissions on macOS" })).toBeInTheDocument();
    expect(screen.getByText("Allowed")).toBeInTheDocument();
    expect(screen.getByText("Not allowed yet")).toBeInTheDocument();
    // Nothing is asked for until the user clicks.
    expect(requests(calls, "openPermission")).toHaveLength(0);
    fireEvent.click(screen.getByRole("button", { name: "Open System Settings for Input Monitoring" }));
    await waitFor(() => expect(screen.getAllByText("Allowed")).toHaveLength(2));
    // Nothing is still needed, so there's no notice to come back.
    expect(screen.queryByText(/Nimble checks again when you return\./)).not.toBeInTheDocument();
    expect(requests(calls, "openPermission")).toEqual([{ kind: "openPermission", which: "inputMonitoring" }]);

    // Back and forward again.
    next("Back");
    expect(rail("Step 1 of 5: Welcome")).toBeInTheDocument();
    next("Get started");
    next();

    expect(rail("Step 3 of 5: Main leader")).toBeInTheDocument();
    // With no leader yet, the first suggestion is chosen.
    const tap = screen.getByRole("button", { name: /^Tap Right ⌘/ });
    expect(tap).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "Main leader: Tap Right ⌘. Click, then press a key." })).toHaveTextContent("Right ⌘");
    const shortcut = screen.getByRole("button", { name: /⌃⌥SpaceShortcut/ });
    fireEvent.click(shortcut);
    expect(shortcut).toHaveAttribute("aria-pressed", "true");
    const hold = screen.getByRole("button", { name: /^Hold Space/ });
    fireEvent.click(hold);
    expect(hold).toHaveAttribute("aria-pressed", "true");
    expect(tap).toHaveAttribute("aria-pressed", "false");
    expect(screen.getAllByRole("status").some((status) => status.textContent === "Hold Space · click the key to choose another")).toBe(true);

    next();
    await waitFor(() => expect(rail("Step 4 of 5: First Bench")).toBeInTheDocument());
    const [first] = savedConfigs(calls);
    expect(first.basedOn).toBe("r1");
    expect(first.config.leaders).toEqual([expect.objectContaining({ name: "Main", trigger: { key: "Space", mode: "hold", holdMs: 300 }, items: [] })]);

    next("Not now");
    expect(rail("Step 5 of 5: Done")).toBeInTheDocument();
    expect(screen.getByText("Hold Space anywhere to open your menu.")).toBeInTheDocument();
    expect(screen.getByText("Set up window management in Workspaces.")).toBeVisible();
    expect(within(sheet()).queryByRole("button", { name: "Skip setup" })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Try it now" }));
    await waitFor(() => expect(requests(calls, "open")).toHaveLength(1));
    const leaderId = savedConfigs(calls)[1].config.leaders[0].id;
    expect(savedConfigs(calls)[1].basedOn).toBe("r2");
    expect(requests(calls, "open")).toEqual([{ kind: "open", leaderId }]);

    expect(setupDismissed()).toBe(false);
    fireEvent.click(screen.getByRole("button", { name: "Go to Workspaces" }));
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(savedConfigs(calls)).toHaveLength(3);
    expect(localStorage.getItem(SETUP_DISMISSED_KEY)).toBe("1");
  });

  it("saves the configuration as it is when setup is skipped early, inventing no key", async () => {
    const calls = backend();
    const onDone = await show();
    next("Skip setup");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(savedConfigs(calls)).toEqual([{ kind: "saveConfig", basedOn: "r1", config: { leaders: [] } }]);
  });

  it("keeps the chosen key when setup is skipped later, or the configuration as it is when that fails", async () => {
    const existing: Leader = {
      id: "main",
      name: "Home",
      trigger: { key: "Control+KeyK", mode: "shortcut", holdMs: 300 },
      helpMode: "delayed",
      helpDelayMs: 2000,
      items: [],
    };
    let saves = 0;
    const calls = backend({
      leaders: [existing],
      saveConfig: () => {
        saves += 1;
        if (saves === 2) throw new Error("That key is taken");
      },
    });
    const onDone = await show();
    next("Get started");
    next();
    fireEvent.click(screen.getByRole("button", { name: /^Hold Space/ }));
    next();
    await waitFor(() => expect(rail("Step 4 of 5: First Bench")).toBeInTheDocument());
    next("Skip setup");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    const held: LeaderConfig = { leaders: [{ ...existing, trigger: { key: "Space", mode: "hold", holdMs: 300 } }] };
    expect(savedConfigs(calls).map((request) => [request.basedOn, request.config])).toEqual([
      ["r1", held],
      ["r2", held],
      ["r2", held],
    ]);
  });

  it("stays on the main leader step and says why when saving fails, and shows an existing leader's key", async () => {
    const existing: Leader = {
      id: "main",
      name: "Home",
      trigger: { key: "Control+KeyK", mode: "shortcut", holdMs: 300 },
      helpMode: "delayed",
      helpDelayMs: 2000,
      items: [],
    };
    let fail = true;
    const calls = backend({
      leaders: [existing],
      saveConfig: () => {
        if (fail) throw new Error("That key is taken");
      },
    });
    await show();
    next("Get started");
    next();
    expect(screen.getByRole("button", { name: "Main leader: ⌃K. Click, then press a key." })).toBeInTheDocument();
    next();
    expect(await screen.findByRole("alert")).toHaveTextContent("Nimble couldn't save your leader.");
    expect(rail("Step 3 of 5: Main leader")).toBeInTheDocument();

    fail = false;
    next();
    await waitFor(() => expect(rail("Step 4 of 5: First Bench")).toBeInTheDocument());
    expect(savedConfigs(calls).slice(-1)[0]?.config.leaders[0]).toEqual(existing);
    next("Not now");
    expect(screen.getByText("Press ⌃K anywhere to open your menu.")).toBeInTheDocument();

    fail = true;
    fireEvent.click(screen.getByRole("button", { name: "Try it now" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Nimble couldn't save your leader.");
    expect(requests(calls, "open")).toHaveLength(0);
  });

  it("records a key for the main leader", async () => {
    let recordFails = false;
    const calls = backend({
      recordTrigger: () => {
        if (recordFails) throw new Error("Recording is busy");
      },
    });
    const onDone = await show();
    next("Get started");
    next();
    const cap = () => screen.getByRole("button", { name: /^(Main leader|Listening)/ });

    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName("Listening. Press the key you want. Esc to stop."));
    expect(requests(calls, "recordTrigger")).toEqual([{ kind: "recordTrigger", enabled: true }]);
    expect(cap()).toHaveFocus();
    expect(cap()).toHaveTextContent("…");

    // Esc stops listening and turns recording off again.
    fireEvent.keyDown(cap(), { key: "Escape", code: "Escape" });
    expect(cap()).toHaveAccessibleName("Main leader: Tap Right ⌘. Click, then press a key.");
    await waitFor(() => expect(requests(calls, "recordTrigger")).toContainEqual({ kind: "recordTrigger", enabled: false }));
    // That Esc doesn't close setup.
    expect(sheet()).toBeInTheDocument();
    expect(onDone).not.toHaveBeenCalled();

    // An ordinary letter cannot open a Tap leader.
    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName(/^Listening/));
    fireEvent.keyDown(cap(), { key: "k", code: "KeyK" });
    expect(screen.getByRole("alert")).toHaveTextContent("Use Tab, Space, F1 to F19");
    fireEvent.keyDown(cap(), { key: "F20", code: "F20" });
    expect(screen.getByRole("alert")).toHaveTextContent("F20 cannot be captured for Tap or Hold");
    // A held-down key repeats and is ignored.
    fireEvent.keyDown(cap(), { key: "F5", code: "F5", repeat: true });
    expect(cap()).toHaveAccessibleName(/^Listening/);
    fireEvent.keyDown(cap(), { key: "F5", code: "F5" });
    expect(cap()).toHaveAccessibleName("Main leader: Tap F5. Click, then press a key.");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    // Keys pressed while not listening do nothing.
    fireEvent.keyDown(cap(), { key: "F6", code: "F6" });
    expect(cap()).toHaveAccessibleName("Main leader: Tap F5. Click, then press a key.");

    // A shortcut waits for its main key, and says what to do without one.
    fireEvent.click(screen.getByRole("button", { name: /⌃⌥SpaceShortcut/ }));
    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName(/^Listening/));
    fireEvent.keyDown(cap(), { key: "Shift", code: "ShiftLeft", shiftKey: true });
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(cap()).toHaveAccessibleName(/^Listening/);
    fireEvent.keyDown(cap(), { key: "Unidentified", code: "Unidentified" });
    expect(screen.getByRole("alert")).toHaveTextContent("Press the main key of the shortcut while holding any modifiers.");
    // Choosing a suggestion clears the message.
    fireEvent.click(screen.getByRole("button", { name: /⌃⌥SpaceShortcut/ }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.keyDown(cap(), { key: "j", code: "KeyJ", ctrlKey: true });
    expect(cap()).toHaveAccessibleName("Main leader: ⌃J. Click, then press a key.");

    // Leaving the key stops listening.
    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName(/^Listening/));
    fireEvent.blur(cap());
    expect(cap()).toHaveAccessibleName("Main leader: ⌃J. Click, then press a key.");

    recordFails = true;
    fireEvent.click(cap());
    expect(await screen.findByRole("alert")).toHaveTextContent("Recording is busy");

    next();
    await waitFor(() => expect(savedConfigs(calls)).toHaveLength(1));
    expect(savedConfigs(calls)[0].config.leaders[0].trigger).toEqual({ key: "Control+KeyJ", mode: "shortcut", holdMs: 300 });
  });

  it("records Right ⌘ independently of the backend's default trigger", async () => {
    backend();
    await show();
    next("Get started");
    next();
    fireEvent.click(screen.getByRole("button", { name: /^Hold Space/ }));
    const cap = () => screen.getByRole("button", { name: /^(Main leader|Listening)/ });
    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName(/^Listening/));
    fireEvent.keyDown(cap(), { key: "Meta", code: "MetaRight", metaKey: true });
    expect(cap()).toHaveAccessibleName("Main leader: Hold Right ⌘. Click, then press a key.");
  });

  it("records F24 on Windows from first-run setup", async () => {
    backend();
    await show({ platform: "windows", wayland: false });
    next("Get started");
    const cap = () => screen.getByRole("button", { name: /^(Main leader|Listening)/ });
    fireEvent.click(cap());
    await waitFor(() => expect(cap()).toHaveAccessibleName(/^Listening/));
    fireEvent.keyDown(cap(), { key: "F24", code: "F24" });
    expect(cap()).toHaveAccessibleName("Main leader: Hold F24. Click, then press a key.");
  });

  it("needs a key before it continues when nothing is suggested", async () => {
    backend({ status: { nativeInput: false, suggestions: [] } });
    await show({ platform: "windows", wayland: false });
    expect(rail("Step 1 of 4: Welcome")).toBeInTheDocument();
    next("Get started");
    expect(rail("Step 2 of 4: Main leader")).toBeInTheDocument();
    const cap = screen.getByRole("button", { name: "Main leader: No key yet. Click, then press a key." });
    expect(cap).toHaveTextContent("—");
    expect(within(sheet()).getByRole("button", { name: "Continue" })).toBeDisabled();
  });

  it("explains shortcut approval on Wayland", async () => {
    backend();
    await show({ platform: "linux", wayland: true });
    next("Get started");
    expect(rail("Step 2 of 5: Shortcuts")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Approve one shortcut" })).toBeInTheDocument();
  });

  it("leaves out the permissions step on X11", async () => {
    backend();
    await show({ platform: "linux", wayland: false });
    next("Get started");
    expect(rail("Step 2 of 4: Main leader")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: /permission|shortcut/i })).not.toBeInTheDocument();
  });

  it("shows a permission that cannot be opened", async () => {
    backend({
      openPermission: () => {
        throw new Error("System Settings is not available");
      },
    });
    await show();
    next("Get started");
    fireEvent.click(screen.getByRole("button", { name: "Open System Settings for Input Monitoring" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("System Settings is not available");
  });

  it("goes to Benches after making the first Bench", async () => {
    vi.spyOn(crypto, "randomUUID").mockReturnValue("1-2-3-4-5");
    const calls = backend();
    const onDone = await show();
    next("Get started");
    next();
    next();
    await waitFor(() => expect(rail("Step 4 of 5: First Bench")).toBeInTheDocument());

    // From what's open now opens the dialog on the capture screen; closing it comes back here.
    fireEvent.click(screen.getByRole("button", { name: /From what's open now/ }));
    expect(screen.getByRole("dialog", { name: "Keep what you have open" })).toBeInTheDocument();
    expect(await screen.findByText(/Capture needs Accessibility\./)).toBeInTheDocument();
    fireEvent.click(within(screen.getByRole("dialog", { name: "Keep what you have open" })).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog", { name: "Keep what you have open" })).not.toBeInTheDocument();
    expect(sheet()).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Start blank/ }));
    const dialog = screen.getByRole("dialog", { name: "Untitled Bench" });
    expect(within(dialog).queryByRole("button", { name: "Back" })).not.toBeInTheDocument();
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Writing" } });
    fireEvent.click(within(dialog).getByRole("button", { name: /Next/ }));
    fireEvent.click(within(dialog).getByRole("button", { name: /Website/ }));
    fireEvent.change(within(dialog).getByLabelText("Address"), { target: { value: "https://docs.example.com" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add website" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Create Bench" }));

    expect(screen.getAllByRole("dialog")).toEqual([sheet()]);
    expect(rail("Step 5 of 5: Done")).toBeInTheDocument();
    await waitFor(() => expect(requests(calls, "save")).toHaveLength(1));
    expect(requests(calls, "save")[0]).toEqual({
      kind: "save",
      folder: "/config",
      basedOn: "w1",
      config: { profiles: [expect.objectContaining({ id: "1-2-3-4-5", name: "Writing", items: [expect.objectContaining({ label: "docs.example.com" })] })] },
    });
    next("Go to Benches");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("workspaces"));
  });

  it("finishes without saving when the configuration could not load", async () => {
    const calls = backend({ loadFails: true });
    const onDone = await show();
    next("Skip setup");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(savedConfigs(calls)).toHaveLength(0);
  });

  it("remembers that setup was skipped even when the configuration can't be saved", async () => {
    const calls = backend({
      saveConfig: () => {
        throw new Error("The disk is full");
      },
    });
    const onDone = await show();
    next("Skip setup");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(savedConfigs(calls)).toHaveLength(1);
    expect(setupDismissed()).toBe(true);
  });

  it("skips setup from the close button or Esc, but not from a click outside", async () => {
    backend();
    const onDone = await show();
    fireEvent.click(screen.getByTestId("scrim"));
    expect(onDone).not.toHaveBeenCalled();
    fireEvent.keyDown(sheet(), { key: "Escape" });
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(setupDismissed()).toBe(true);
  });

  it("keeps Skip setup on every step before Done and goes to Workspaces without creating a workspace", async () => {
    const calls = backend();
    const onDone = await show();
    for (const name of ["Get started", "Continue", "Continue"]) {
      expect(within(sheet()).getByRole("button", { name: "Skip setup" })).toBeVisible();
      next(name);
      await waitFor(() => expect(within(sheet()).getByRole("button", { name: "Skip setup" })).toBeInTheDocument());
    }
    await waitFor(() => expect(rail("Step 4 of 5: First Bench")).toBeInTheDocument());
    expect(screen.getByText(/This is optional\./)).toBeInTheDocument();
    next("Skip setup");
    await waitFor(() => expect(onDone).toHaveBeenCalledWith("live-workspaces"));
    expect(requests(calls, "save")).toHaveLength(0);
  });

  it("marks steps as current, completed or upcoming, reopens completed ones and moves focus to each step", async () => {
    backend();
    await show();
    expect(screen.getByText(", current step").parentElement).toHaveAttribute("aria-current", "step");
    expect(within(sheet()).getByRole("button", { name: "Get started" })).toHaveFocus();
    expect(screen.getByText("Step 1 of 5")).toBeInTheDocument();
    // Upcoming steps can't be opened yet.
    expect(within(rail("Step 1 of 5: Welcome")).queryAllByRole("button")).toHaveLength(0);

    next("Get started");
    expect(screen.getByRole("heading", { name: "Two permissions on macOS" })).toHaveFocus();
    next();
    expect(screen.getByRole("heading", { name: "Choose your main leader" })).toHaveFocus();
    const steps = rail("Step 3 of 5: Main leader");
    expect(within(steps).getAllByRole("button").map((button) => button.textContent)).toEqual(["Welcome, completed", "Permissions, completed"]);

    fireEvent.click(within(steps).getByRole("button", { name: /^Welcome/ }));
    expect(rail("Step 1 of 5: Welcome")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Welcome to Nimble" })).toHaveFocus();
    // The step it came from wasn't finished, so it stays ahead.
    expect(within(rail("Step 1 of 5: Welcome")).getAllByRole("button")).toHaveLength(1);
    fireEvent.click(within(rail("Step 1 of 5: Welcome")).getByRole("button", { name: /^Permissions/ }));
    expect(rail("Step 2 of 5: Permissions")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Two permissions on macOS" })).toHaveFocus();
  });

  it("checks permissions again on return and says when a check fails", async () => {
    let fail = false;
    const calls = backend({
      permissions: { accessibility: "needed", inputMonitoring: "needed" },
      checkPermissions: () => {
        if (fail) throw new Error("Couldn't read permissions");
      },
    });
    await show();
    next("Get started");
    expect(screen.getAllByText("Not allowed yet")).toHaveLength(2);
    expect(screen.getByText(/allow them later in Settings → Permissions/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Check again" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open System Settings for Accessibility" }));
    await waitFor(() => expect(screen.getAllByText("Not allowed yet")).toHaveLength(1));

    const before = requests(calls, "permissions").length;
    fireEvent.focus(window);
    await waitFor(() => expect(requests(calls, "permissions")).toHaveLength(before + 1));

    fail = true;
    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Couldn't read permissions");
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());

    // Once nothing is still needed, the notice to come back goes away.
    expect(screen.getByText(/Nimble checks again when you return\./)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open System Settings for Input Monitoring" }));
    await waitFor(() => expect(screen.getAllByText("Allowed")).toHaveLength(2));
    fireEvent.focus(window);
    await waitFor(() => expect(screen.queryByText(/Nimble checks again when you return\./)).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: "Check again" })).not.toBeInTheDocument();

    // Permissions can wait for Settings.
    next();
    expect(rail("Step 3 of 5: Main leader")).toBeInTheDocument();
  });
});
