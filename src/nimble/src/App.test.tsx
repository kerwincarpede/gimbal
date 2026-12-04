import { emit } from "@tauri-apps/api/event";
import { BAR_OPEN_PAGE_EVENT, BAR_OPEN_WORKSPACES_EVENT } from "./bar/api";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { resetSettings } from "./runtime/settingStore";
import { beforeEach, describe, expect, it } from "vitest";
import type { UpdateInfo } from "./app/updates";
import App from "./App";
import type { LeaderRequest } from "./leader/api";
import type { Leader, LeaderConfig } from "./leader/types";
import type { Platform } from "./runtime/types";
import { mockCommands, type CommandCall } from "./test/mockCommands";
import type { WorkspaceSnapshot } from "./workspace/api";

const MAIN: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "Control+Alt+Space", mode: "shortcut", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [],
};

const DEV: Leader = { ...MAIN, id: "dev", name: "Dev", trigger: { key: "F5", mode: "shortcut", holdMs: 300 } };

const WORKSPACES: WorkspaceSnapshot = { folder: "/home/me/.config/nimble", revision: "w1", recoveredFrom: null, config: { profiles: [] }, profileErrors: {} };

interface Backend {
  platform?: Platform;
  firstRun?: boolean;
  update?: string | null;
  leaders?: LeaderConfig;
  textScale?: number;
  /** Makes every leader save fail. */
  saveFails?: boolean;
}

function offer(version: string): UpdateInfo {
  return { current: "0.4.0", version, date: "2026-11-12T09:00:00Z", changes: [{ version, items: ["Choose a text size"] }] };
}

/** A whole backend: an empty set of workspaces and the given leaders. */
const DEFAULT_LEADERS = { leaders: [MAIN, DEV] };

function backend({ platform = "linux", firstRun = false, update = null, leaders = DEFAULT_LEADERS, textScale = 110, saveFails = false }: Backend = {}): CommandCall[] {
  // Setup opens on any computer that hasn't dismissed it; `firstRun` stands
  // for one that hasn't, with nothing saved yet.
  localStorage.setItem("nimble.view", "workspaces");
  if (!firstRun) localStorage.setItem("nimble.setupDismissed", "1");
  if (firstRun && leaders === DEFAULT_LEADERS) leaders = { leaders: [] };
  let revision = 1;
  let scale = textScale;
  let benches = WORKSPACES;
  return mockCommands({
    app_info: () => ({ name: "Nimble", version: "0.4.0" }),
    text_scale: () => scale,
    set_text_scale: (args) => (scale = args.scale),
    theme: () => "system",
    step_text_scale: ({ step }) => (scale = step === "reset" ? 110 : Math.max(85, Math.min(130, scale + (step === "bigger" ? 5 : -5)))),
    fake_update: () => null,
    check_update: () => (update ? offer(update) : null),
    update_channel: () => "stable",
    set_update_channel: () => null,
    highlight_request: ({ request }) => {
      if (request.kind === "support") return { backend: platform === "linux" ? "x11" : platform, compositor: null, composited: true };
      throw new Error(`Unexpected highlight ${request.kind}`);
    },
    runtime_request: ({ request }) => {
      switch (request.kind) {
        case "platform":
          return platform;
        case "firstRun":
          return firstRun;
        case "permissions":
          return { accessibility: "notNeeded", inputMonitoring: "notNeeded" };
        case "startAtLogin":
          return false;
        case "background":
          return { tray: true };
        case "revision":
          return `r${revision}`;
        default:
          throw new Error(`Unexpected runtime ${request.kind}`);
      }
    },
    live_workspace_request: ({ request }) => {
      if (request.kind === "load") return {
        folder: WORKSPACES.folder, revision: "r1", upgraded: false, upgradeError: null,
        problem: null, notice: null, benches: [], workspaces: [], overlay: "",
        tiling: null, leaderKeys: [], status: { ownership: "unsupported", displays: [] },
      };
      throw new Error(`Unexpected live Workspace ${request.kind}`);
    },
    workspace_request: ({ request }) => {
      switch (request.kind) {
        case "displays":
          return { platform, displays: [], wayland: false, unavailable: null };
        case "load":
          return benches;
        case "save":
          benches = { ...benches, config: request.config, revision: "w2" };
          return benches;
        case "checkApps":
          return request.apps.map(() => true);
        case "appRules":
          return { folder: WORKSPACES.folder, revision: "r1", problem: null, float: [], exclude: [], pendingReleases: [], problems: [] };
        case "openWindows":
          return { available: false, reason: "Not here", displays: [], windows: [] };
        case "activation":
          return null;
        default:
          throw new Error(`Unexpected workspace ${request.kind}`);
      }
    },
    leader_request: ({ request }) => {
      switch (request.kind) {
        case "load":
          return { config: leaders, revision: `r${revision}`, recoveredFrom: null };
        case "status":
          return { error: null, suggestions: [], nativeInput: true, portal: { state: "notUsed" } };
        case "saveConfig":
          if (saveFails) throw new Error("The disk is full");
          revision += 1;
          return { revision: `r${revision}` };
        case "recordTrigger":
          return null;
        default:
          throw new Error(`Unexpected leader ${request.kind}`);
      }
    },
  });
}

function leaderRequests(calls: CommandCall[], kind: LeaderRequest["kind"]): LeaderRequest[] {
  return calls
    .filter((call) => call.cmd === "leader_request")
    .map((call) => (call.payload as { request: LeaderRequest }).request)
    .filter((request) => request.kind === kind);
}

function sections() {
  return screen.getByRole("navigation", { name: "Sections" });
}

/** Waits until the host platform has arrived, which the gear's title names. */
async function ready(shortcut: string) {
  await waitFor(() => expect(screen.getByRole("button", { name: "Settings" })).toHaveAttribute("title", `Settings (${shortcut})`));
}

it("opens Workspaces when the bar's overflow button reopens Nimble", async () => {
  backend({ platform: "macos" });
  render(<App />);
  expect(within(sections()).getByRole("button", { name: "Benches" })).toHaveAttribute("aria-current", "page");

  await act(() => emit(BAR_OPEN_WORKSPACES_EVENT));
  expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");
});

it("opens the Bar page after Focus on macOS, from the toolbar or a bar", async () => {
  localStorage.clear();
  backend({ platform: "macos" });
  render(<App />);
  await ready("⌘ ,");
  const names = within(sections()).getAllByRole("button").map((button) => button.textContent);
  expect(names.slice(-2)).toEqual(["Focus", "Bar"]);
  fireEvent.click(within(sections()).getByRole("button", { name: "Bar" }));
  expect(await screen.findByRole("heading", { name: "Workspace bar" })).toBeInTheDocument();
  expect(within(sections()).getByRole("button", { name: "Bar" })).toHaveAttribute("aria-current", "page");

  fireEvent.click(within(sections()).getByRole("button", { name: "Benches" }));
  await act(() => emit(BAR_OPEN_PAGE_EVENT));
  expect(within(sections()).getByRole("button", { name: "Bar" })).toHaveAttribute("aria-current", "page");
});

it("has no Bar page off macOS, even when one was remembered", async () => {
  localStorage.clear();
  backend({ platform: "linux" });
  localStorage.setItem("nimble.view", "bar");
  render(<App />);
  await ready("Ctrl ,");
  expect(within(sections()).queryByRole("button", { name: "Bar" })).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Workspace bar" })).not.toBeInTheDocument();
  expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");
});

describe("App", () => {
  beforeEach(() => localStorage.clear());

  it("opens on Benches and moves between the two places", async () => {
    backend();
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Benches" })).toHaveAttribute("aria-current", "page");

    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    expect(await screen.findByRole("heading", { name: "Leader Cuts" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Leader Cuts" })).toHaveAttribute("aria-current", "page");

    fireEvent.click(within(sections()).getByRole("button", { name: "Benches" }));
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
  });

  it("opens Focus from the toolbar", async () => {
    backend();
    render(<App />);
    await screen.findByRole("heading", { name: "Open a whole project in one go" });
    fireEvent.click(within(sections()).getByRole("button", { name: "Focus" }));
    expect(await screen.findByRole("heading", { name: "Focus" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Focus" })).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("switch", { name: "Highlight the focused window" })).toHaveAttribute("aria-checked", "false");
  });

  it("shows each saved leader's key in the toolbar and opens that leader in Leader Cuts", async () => {
    backend();
    render(<App />);
    const group = await screen.findByRole("group", { name: "Your leaders" });
    expect(within(group).getByRole("button", { name: "Main leader, Ctrl+Alt+Space" })).toHaveTextContent("Ctrl+Alt+Space");
    fireEvent.click(within(group).getByRole("button", { name: "Dev leader, F5" }));
    const list = await screen.findByRole("list", { name: "Leaders" });
    expect(within(list).getByRole("button", { name: /^(?!Edit ).*Dev/ })).toHaveAttribute("aria-current", "true");
    expect(within(list).getByRole("button", { name: /^(?!Edit ).*Main/ })).toHaveAttribute("aria-current", "false");
  });

  it("marks the window while Leader Cuts has unsaved changes", async () => {
    resetSettings({ autosave: false });
    backend();
    const { container } = render(<App />);
    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    fireEvent.click(await screen.findByRole("button", { name: "Add leader" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Add leader" })).getByRole("button", { name: "Add leader" }));
    expect(container.querySelector(".app")).toHaveClass("dirty");
    expect(screen.getByRole("region", { name: "Unsaved changes" })).toHaveAttribute("aria-hidden", "false");
    resetSettings();
  });

  it("opens Settings from the gear and closes it", async () => {
    backend();
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("heading", { name: "General" })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
  });

  it("opens Settings with Ctrl , on Linux", async () => {
    backend({ platform: "linux" });
    render(<App />);
    await ready("Ctrl ,");
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
  });

  it("opens Settings with ⌘ , on macOS, keeping the section already open", async () => {
    backend({ platform: "macos" });
    render(<App />);
    await ready("⌘ ,");
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    expect(screen.queryByRole("dialog", { name: "Settings" })).not.toBeInTheDocument();
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Updates" }));
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    expect(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("heading", { name: "Updates" })).toBeInTheDocument();
  });

  it("opens Workspaces after skipping setup, saves the leaders and remembers dismissal", async () => {
    const calls = backend({ firstRun: true });
    const { unmount } = render(<App />);
    const setup = await screen.findByRole("dialog", { name: "Set up Nimble" });
    expect(within(setup).getByRole("heading", { name: "Welcome to Nimble" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Sections" })).toBeInTheDocument();
    await waitFor(() => expect(leaderRequests(calls, "load")).toHaveLength(1));
    await waitFor(() => expect(leaderRequests(calls, "status")).toHaveLength(1));
    fireEvent.click(within(setup).getByRole("button", { name: "Skip setup" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument());
    expect(await screen.findByText("No Workspaces yet")).toBeVisible();
    expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");
    expect(leaderRequests(calls, "saveConfig").length).toBeGreaterThan(0);

    // The next launch doesn't open setup again, even while the backend still reports a first run.
    unmount();
    backend({ firstRun: true });
    render(<App />);
    await ready("Ctrl ,");
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument();
  });

  it("shows setup on a computer that hasn't dismissed it, even when the folder has leaders, skipping the leader step", async () => {
    backend({ platform: "macos" });
    localStorage.removeItem("nimble.setupDismissed");
    render(<App />);
    const setup = await screen.findByRole("dialog", { name: "Set up Nimble" });
    expect(within(setup).queryByText("Main leader")).not.toBeInTheDocument();
    expect(within(setup).getByText("Permissions")).toBeInTheDocument();
  });

  it("remembers skipping setup when the configuration can't be saved", async () => {
    backend({ firstRun: true, saveFails: true });
    const { unmount } = render(<App />);
    const setup = await screen.findByRole("dialog", { name: "Set up Nimble" });
    await ready("Ctrl ,");
    fireEvent.click(within(setup).getByRole("button", { name: "Skip setup" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument());

    unmount();
    backend({ firstRun: true, saveFails: true });
    render(<App />);
    await ready("Ctrl ,");
    expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument();
  });

  it("goes to the page first-run setup ends on", async () => {
    backend({ firstRun: true });
    render(<App />);
    await ready("Ctrl ,");
    fireEvent.click(await screen.findByRole("button", { name: "Get started" }));
    // X11 has nothing to allow, so the leader comes next.
    expect(await screen.findByRole("heading", { name: "Choose your main leader" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.click(await screen.findByRole("button", { name: "Not now" }));
    fireEvent.click(await screen.findByRole("button", { name: "Go to Workspaces" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument());
    expect(await screen.findByText("No Workspaces yet")).toBeVisible();
    expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");
  });

  it("still opens Benches when setup created a Bench", async () => {
    const calls = backend({ firstRun: true });
    render(<App />);
    await ready("Ctrl ,");
    fireEvent.click(await screen.findByRole("button", { name: "Get started" }));
    fireEvent.click(await screen.findByRole("button", { name: "Continue" }));
    await screen.findByRole("heading", { name: "Make your first Bench" });
    fireEvent.click(within(screen.getByRole("dialog", { name: "Set up Nimble" })).getByRole("button", { name: /Start blank/ }));
    const dialog = screen.getByRole("dialog", { name: "Untitled Bench" });
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Writing" } });
    fireEvent.click(within(dialog).getByRole("button", { name: /Next/ }));
    fireEvent.click(within(dialog).getByRole("button", { name: /Website/ }));
    fireEvent.change(within(dialog).getByLabelText("Address"), { target: { value: "https://docs.example.com" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add website" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Create Bench" }));
    await waitFor(() => expect(calls.some((call) => call.cmd === "workspace_request"
      && (call.payload as { request: { kind: string } }).request.kind === "save")).toBe(true));
    fireEvent.click(await screen.findByRole("button", { name: "Go to Benches" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Set up Nimble" })).not.toBeInTheDocument());
    expect(within(sections()).getByRole("button", { name: "Benches" })).toHaveAttribute("aria-current", "page");
    expect(await screen.findByRole("button", { name: "Writing, 1 thing · no layout" })).toBeVisible();
  });

  it("never opens anything for an update a check found, but offers it in the toolbar", async () => {
    backend({ update: "0.5.0" });
    render(<App />);
    const chip = await screen.findByRole("button", { name: "Update available: Nimble 0.5.0" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(chip);
    const dialog = screen.getByRole("dialog", { name: "Updates" });
    expect(within(dialog).getByText("Nimble 0.5.0 is available")).toBeInTheDocument();
    expect(within(dialog).getByRole("region", { name: "Changes in 0.5.0" })).toHaveTextContent("Choose a text size");
    fireEvent.click(within(dialog).getByRole("button", { name: "Later" }));
    expect(screen.queryByRole("dialog", { name: "Updates" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Update available: Nimble 0.5.0" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("button", { name: "Updates" }));
    expect(screen.getByText("Nimble 0.5.0 is available")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Install…" }));
    expect(screen.getByRole("dialog", { name: "Updates" })).toBeInTheDocument();
  });

  it("opens the Updates dialog for Check now in Settings", async () => {
    backend({ update: null });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("button", { name: "Updates" }));
    fireEvent.click(await screen.findByRole("button", { name: "Check now" }));
    const dialog = screen.getByRole("dialog", { name: "Updates" });
    expect(await within(dialog).findByText("Nimble is up to date")).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "OK" }));
    expect(screen.queryByRole("dialog", { name: "Updates" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Settings" })).toBeInTheDocument();
  });

  it("changes the text size with Ctrl +, - and 0, and Settings follows", async () => {
    const calls = backend({ platform: "linux" });
    render(<App />);
    await ready("Ctrl ,");
    fireEvent.keyDown(window, { key: "=", ctrlKey: true });
    fireEvent.keyDown(window, { key: "=", metaKey: true });
    fireEvent.keyDown(window, { key: "-", ctrlKey: true, altKey: true });
    await waitFor(() => expect(calls.filter((call) => call.cmd === "step_text_scale")).toHaveLength(1));
    fireEvent.keyDown(window, { key: ",", ctrlKey: true });
    fireEvent.click(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("button", { name: "Appearance" }));
    await waitFor(() => expect(screen.getByRole("slider", { name: "Text size" })).toHaveValue("115"));
    fireEvent.keyDown(window, { key: "-", ctrlKey: true });
    await waitFor(() => expect(screen.getByRole("slider", { name: "Text size" })).toHaveValue("110"));
    fireEvent.keyDown(window, { key: "0", ctrlKey: true });
    // A field recording a key press keeps it: the window does not resize.
    const field = document.createElement("input");
    document.body.append(field);
    field.addEventListener("keydown", (event) => event.preventDefault());
    fireEvent.keyDown(field, { key: "-", ctrlKey: true });
    field.remove();
    expect(calls.filter((call) => call.cmd === "step_text_scale").map((call) => call.payload)).toEqual([
      { step: "bigger" },
      { step: "smaller" },
      { step: "reset" },
    ]);
  });

  it("offers nothing when Nimble is up to date", async () => {
    backend({ update: null });
    render(<App />);
    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("button", { name: "Updates" }));
    expect(await screen.findByText("Up to date")).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: "Updates" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Update available/ })).not.toBeInTheDocument();
  });

  it("shows the version and channel right of Settings in both views, which opens Updates", async () => {
    const calls = backend({ update: null });
    render(<App />);
    const badge = await screen.findByRole("button", { name: "Nimble 0.4.0, Stable channel" });
    expect(screen.getByRole("button", { name: "Settings" }).nextElementSibling).toBe(badge);
    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    expect(await screen.findByRole("heading", { name: "Leader Cuts" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Settings" }).nextElementSibling).toBe(screen.getByRole("button", { name: "Nimble 0.4.0, Stable channel" }));
    fireEvent.click(screen.getByRole("button", { name: "Nimble 0.4.0, Stable channel" }));
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("heading", { name: "Updates" })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Edge" }));
    expect(await screen.findByRole("button", { name: "Nimble 0.4.0, Edge channel" })).toBeInTheDocument();
    expect(calls).toContainEqual({ cmd: "set_update_channel", payload: { channel: "edge" } });
    await waitFor(() => expect(calls.filter((call) => call.cmd === "check_update")).toHaveLength(2));
  });
});
