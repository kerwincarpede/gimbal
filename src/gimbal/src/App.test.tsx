import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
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

const WORKSPACES: WorkspaceSnapshot = { folder: "/home/me/.config/gimbal", revision: "w1", recoveredFrom: null, config: { profiles: [] }, profileErrors: {} };

interface Backend {
  platform?: Platform;
  firstRun?: boolean;
  update?: string | null;
  leaders?: LeaderConfig;
  textScale?: number;
}

function offer(version: string): UpdateInfo {
  return { current: "0.4.0", version, date: "2026-11-12T09:00:00Z", changes: [{ version, items: ["Choose a text size"] }] };
}

/** A whole backend: an empty set of workspaces and the given leaders. */
function backend({ platform = "linux", firstRun = false, update = null, leaders = { leaders: [MAIN, DEV] }, textScale = 110 }: Backend = {}): CommandCall[] {
  let revision = 1;
  let scale = textScale;
  return mockCommands({
    app_info: () => ({ name: "Gimbal", version: "0.4.0" }),
    text_scale: () => scale,
    set_text_scale: (args) => (scale = args.scale),
    step_text_scale: ({ step }) => (scale = step === "reset" ? 110 : Math.max(85, Math.min(130, scale + (step === "bigger" ? 5 : -5)))),
    fake_update: () => null,
    check_update: () => (update ? offer(update) : null),
    update_channel: () => "stable",
    set_update_channel: () => null,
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
    workspace_request: ({ request }) => {
      switch (request.kind) {
        case "displays":
          return { platform, displays: [], wayland: false, unavailable: null };
        case "load":
          return WORKSPACES;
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

describe("App", () => {
  it("opens on Workspaces and moves between the two places", async () => {
    backend();
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");

    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    expect(await screen.findByRole("heading", { name: "Leader Cuts" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Leader Cuts" })).toHaveAttribute("aria-current", "page");

    fireEvent.click(within(sections()).getByRole("button", { name: "Workspaces" }));
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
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
    localStorage.setItem("gimbal.leaderCuts.autosave", "off");
    backend();
    const { container } = render(<App />);
    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    fireEvent.click(await screen.findByRole("button", { name: "Add leader" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Add leader" })).getByRole("button", { name: "Add leader" }));
    expect(container.querySelector(".app")).toHaveClass("dirty");
    expect(screen.getByRole("region", { name: "Unsaved changes" })).toHaveAttribute("aria-hidden", "false");
    localStorage.removeItem("gimbal.leaderCuts.autosave");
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

  it("shows first-run setup instead of the pages, and Skip setup saves the leaders and finishes", async () => {
    const calls = backend({ firstRun: true });
    render(<App />);
    expect(await screen.findByRole("heading", { name: "Welcome to Gimbal" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Sections" })).not.toBeInTheDocument();
    await waitFor(() => expect(leaderRequests(calls, "load")).toHaveLength(1));
    await waitFor(() => expect(leaderRequests(calls, "status")).toHaveLength(1));
    fireEvent.click(screen.getByRole("button", { name: "Skip setup" }));
    expect(await screen.findByRole("navigation", { name: "Sections" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Welcome to Gimbal" })).not.toBeInTheDocument();
    expect(leaderRequests(calls, "saveConfig").length).toBeGreaterThan(0);
  });

  it("goes to the page first-run setup ends on", async () => {
    backend({ firstRun: true });
    render(<App />);
    fireEvent.click(await screen.findByRole("button", { name: "Get started" }));
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    expect(await screen.findByRole("heading", { name: "Choose your main leader" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    fireEvent.click(await screen.findByRole("button", { name: "Not now" }));
    fireEvent.click(await screen.findByRole("button", { name: "Go to workspaces" }));
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();
    expect(within(sections()).getByRole("button", { name: "Workspaces" })).toHaveAttribute("aria-current", "page");
  });

  it("never opens anything for an update a check found, but offers it in the toolbar", async () => {
    backend({ update: "0.5.0" });
    render(<App />);
    const chip = await screen.findByRole("button", { name: "Update available: Gimbal 0.5.0" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(chip);
    const dialog = screen.getByRole("dialog", { name: "Updates" });
    expect(within(dialog).getByText("Gimbal 0.5.0 is available")).toBeInTheDocument();
    expect(within(dialog).getByRole("region", { name: "Changes in 0.5.0" })).toHaveTextContent("Choose a text size");
    fireEvent.click(within(dialog).getByRole("button", { name: "Later" }));
    expect(screen.queryByRole("dialog", { name: "Updates" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Update available: Gimbal 0.5.0" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Settings" }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Settings" })).getByRole("button", { name: "Updates" }));
    expect(screen.getByText("Gimbal 0.5.0 is available")).toBeInTheDocument();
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
    expect(await within(dialog).findByText("Gimbal is up to date")).toBeInTheDocument();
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

  it("offers nothing when Gimbal is up to date", async () => {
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
    const badge = await screen.findByRole("button", { name: "Gimbal 0.4.0, Stable channel" });
    expect(screen.getByRole("button", { name: "Settings" }).nextElementSibling).toBe(badge);
    fireEvent.click(within(sections()).getByRole("button", { name: "Leader Cuts" }));
    expect(await screen.findByRole("heading", { name: "Leader Cuts" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Settings" }).nextElementSibling).toBe(screen.getByRole("button", { name: "Gimbal 0.4.0, Stable channel" }));
    fireEvent.click(screen.getByRole("button", { name: "Gimbal 0.4.0, Stable channel" }));
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    expect(within(dialog).getByRole("heading", { name: "Updates" })).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("radio", { name: "Edge" }));
    expect(await screen.findByRole("button", { name: "Gimbal 0.4.0, Edge channel" })).toBeInTheDocument();
    expect(calls).toContainEqual({ cmd: "set_update_channel", payload: { channel: "edge" } });
    await waitFor(() => expect(calls.filter((call) => call.cmd === "check_update")).toHaveLength(2));
  });
});
