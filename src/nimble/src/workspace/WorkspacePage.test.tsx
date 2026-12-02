import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { resetSettings } from "../runtime/settingStore";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext, type Host } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import type { LeaderFocus } from "../leader/LeaderPage";
import SaveBar from "../leader/SaveBar";
import type { Leader } from "../leader/types";
import { LeadersContext, useLeaderStore } from "../leader/useLeaders";
import type { Action, AppId, Target } from "../runtime/types";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { Activation, ActivityEntry, OpenWindows, Profile, SavedLayout, WorkspaceConfig, WorkspaceDisplay, WorkspaceRequest, WorkspaceSnapshot } from "./api";
import { forgetInstalledApps } from "./apps";
import { WorkspacesContext, useWorkspaceStore } from "./useWorkspaces";
import WorkspacePage from "./WorkspacePage";

const OFF: Target = { type: "unavailable" };
const FIGMA: AppId = { kind: "bundleId", id: "com.figma.Desktop" };
const SLACK: AppId = { kind: "bundleId", id: "com.tinyspeck.slackmacgap" };
const LINEAR: AppId = { kind: "bundleId", id: "com.linear" };

function app(id: string, label: string, appId: AppId): Action {
  return { id, label, targets: { macos: { type: "app", app: appId }, windows: OFF, linux: OFF } };
}

const figma = app("figma", "Figma", FIGMA);
const slack = app("slack", "Slack", SLACK);
const notes: Action = { id: "notes", label: "Notes", targets: { macos: { type: "folder", path: "~/Notes" }, windows: OFF, linux: OFF } };

const builtIn: WorkspaceDisplay = { id: "d1", name: "Built-in", workArea: { x: 0, y: 0, width: 1512, height: 944 }, primary: true };
const desk: SavedLayout = {
  platform: "macos",
  displays: ["d1"],
  displayNames: { d1: "Built-in" },
  placements: [{ id: "p1", itemId: "figma", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 } }],
};

const clientWork: Profile = { id: "work", name: "Client work", items: [figma, slack], layouts: [desk], color: 2, glyph: "square" };
const writing: Profile = { id: "writing", name: "Writing", items: [notes] };

const mainLeader: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "Control+Space", mode: "shortcut", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [{ type: "workspace", key: "c", label: "Launch Client work", profileId: "work", mode: "activate" }],
};

function openWindows(windows: OpenWindows["windows"] = [{ id: "w1", app: FIGMA, appName: "Figma", title: "Design", displayId: "d1", rect: { x: 0, y: 0, width: 60, height: 100 } }]): OpenWindows {
  return { available: true, reason: null, displays: [builtIn], windows };
}

function running(state: Activation["state"] = "running", patch: Partial<Activation> = {}): Activation {
  const done = state === "finished";
  return {
    id: 7,
    profileName: "Client work",
    mode: "activate",
    state,
    items: [
      { id: "figma", label: "Figma", result: { state: done ? "completed" : "running" } },
      { id: "slack", label: "Slack", result: { state: done ? "completed" : "pending" } },
    ],
    layout: null,
    ...patch,
  };
}

interface Options {
  profiles?: Profile[];
  leaders?: Leader[];
  installed?: (app: AppId) => boolean;
  open?: () => OpenWindows;
  /** What the `activation` status query answers. */
  activation?: () => Activation | null;
  activate?: () => Activation;
  switch?: () => Activation;
  restore?: () => Activation;
  cancel?: () => Activation | null;
  activity?: () => ActivityEntry[];
  load?: (count: number) => WorkspaceSnapshot;
  snapshot?: Partial<WorkspaceSnapshot>;
  /** Refuses every save with this message, as for a broken workspaces.toml. */
  refuse?: string;
  benchFile?: "benches" | "workspaces";
  /** Bundle IDs App rules exclude. */
  excluded?: string[];
}

/** A stateful backend: saves become the next load, each with a new revision. */
function backend(options: Options = {}) {
  let revision = 1;
  let loads = 0;
  let config: WorkspaceConfig = { profiles: options.profiles ?? [clientWork, writing] };
  const snapshot = (): WorkspaceSnapshot => ({ folder: "/config", revision: `r${revision}`, recoveredFrom: null, config, profileErrors: {}, ...options.snapshot });
  const calls = mockCommands({
    workspace_request: ({ request }) => {
      switch (request.kind) {
        case "load":
          loads += 1;
          return options.load ? options.load(loads) : snapshot();
        case "save":
          if (options.refuse) throw new Error(options.refuse);
          revision += 1;
          config = request.config;
          return snapshot();
        case "deskNames":
          return ["Code", "Mail"];
        case "excludedApps":
          return request.apps.map((app) => app.kind === "bundleId" && (options.excluded ?? []).includes(app.id));
        case "displays":
          return { platform: "macos", displays: [builtIn], wayland: false, unavailable: null };
        case "openWindows":
          return options.open ? options.open() : openWindows();
        case "checkApps":
          return request.apps.map((a) => options.installed?.(a) ?? true);
        case "activation":
          return options.activation ? options.activation() : null;
        case "activate":
          return (options.activate ?? (() => running()))();
        case "switch":
          return (options.switch ?? (() => running("running", { mode: "switch" })))();
        case "restore":
          return (options.restore ?? (() => running("running", { mode: "restore" })))();
        case "cancel":
          return options.cancel ? options.cancel() : null;
        case "activity":
          return options.activity ? options.activity() : [];
        case "apps":
          return [{ name: "Linear", app: LINEAR }];
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
    leader_request: ({ request }) => {
      if (request.kind === "load") return { config: { leaders: options.leaders ?? [mainLeader] }, revision: "lr1", recoveredFrom: null };
      if (request.kind === "status") return { error: null, suggestions: [], nativeInput: true, portal: { state: "notUsed" } };
      if (request.kind === "saveConfig") return { revision: "lr2" };
      throw new Error(`Unexpected ${request.kind}`);
    },
    runtime_request: ({ request }) => {
      if (request.kind === "pickFolder") return "/Users/me/Projects";
      if (request.kind === "files") {
        const name = `${options.benchFile ?? "benches"}.toml`;
        return [{ name, path: `/config/${name}`, exists: config.profiles.length > 0, linked: false, canRename: false }];
      }
      if (request.kind === "readFile") return { text: "version = 1\n", revision: "f1" };
      if (request.kind === "checkFile") return [];
      if (request.kind === "saveFile") return { saved: true, errors: [] };
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  return calls;
}

function Harness({ host, onShowLeader }: { host: Host; onShowLeader: (focus: LeaderFocus) => void }) {
  const workspaces = useWorkspaceStore();
  const leaders = useLeaderStore();
  return (
    <HostContext.Provider value={host}>
      <WorkspacesContext.Provider value={workspaces}>
        <LeadersContext.Provider value={leaders}>
          <ToastProvider>
            <WorkspacePage onShowLeader={onShowLeader} />
            <SaveBar />
          </ToastProvider>
        </LeadersContext.Provider>
      </WorkspacesContext.Provider>
    </HostContext.Provider>
  );
}

function renderPage(host: Host = { platform: "macos", wayland: false }) {
  const onShowLeader = vi.fn();
  render(<Harness host={host} onShowLeader={onShowLeader} />);
  return { onShowLeader };
}

function requests(calls: CommandCall[], kind: WorkspaceRequest["kind"]): WorkspaceRequest[] {
  return calls
    .filter(({ cmd }) => cmd === "workspace_request")
    .map(({ payload }) => (payload as { request: WorkspaceRequest }).request)
    .filter((request) => request.kind === kind);
}

/** The profiles the last save sent. */
function lastSaved(calls: CommandCall[]): Profile[] {
  const saves = requests(calls, "save");
  const last = saves[saves.length - 1];
  return last?.kind === "save" ? last.config.profiles : [];
}

/** The last item of the first workspace the last save sent. */
function lastItem(calls: CommandCall[]): Action | undefined {
  const items = lastSaved(calls)[0]?.items ?? [];
  return items[items.length - 1];
}

function toasts() {
  return document.querySelector(".toasts") as HTMLElement;
}

const inspector = () => screen.getByRole("region", { name: "Selected bench" });
const list = () => screen.getByRole("list", { name: "Bench list" });

/** The list row for the bench called `name`. */
function row(name: string): HTMLElement {
  const found = within(list()).getAllByRole("button").find((button) => button.querySelector("b")?.textContent === name);
  if (!found) throw new Error(`No row for ${name}`);
  return found;
}

/** Waits for the list and the inspector to show. */
async function loaded() {
  await screen.findByRole("list", { name: "Bench list" });
}

beforeEach(() => {
  forgetInstalledApps();
});

describe("WorkspacePage", () => {
  it("says it is loading, then shows a failed load with Try again", async () => {
    const calls = backend({
      load: (count) => {
        if (count === 1) throw new Error("disk is busy");
        return { folder: "/config", revision: "r1", recoveredFrom: null, config: { profiles: [writing] }, profileErrors: {} };
      },
    });
    renderPage();
    expect(screen.getByText("Loading benches…")).toHaveAttribute("role", "status");
    expect(await screen.findByText(/disk is busy/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("heading", { name: "Benches" })).toBeInTheDocument();
    expect(requests(calls, "load")).toHaveLength(2);
  });

  it("starts empty and opens the New bench dialog either way", async () => {
    backend({ profiles: [] });
    renderPage();
    expect(await screen.findByRole("heading", { name: "Open a whole project in one go" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Start blank" }));
    expect(screen.getByRole("dialog", { name: "Untitled bench" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "From what's open now" }));
    expect(screen.getByRole("dialog", { name: "Keep what you have open" })).toBeInTheDocument();
    expect(await screen.findByRole("checkbox", { name: /Figma/ })).not.toBeChecked();
  });

  it("creates a bench from what's open and selects it", async () => {
    const calls = backend({ profiles: [writing] });
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "New" }));
    const dialog = screen.getByRole("dialog", { name: "How do you want to start?" });
    fireEvent.click(within(dialog).getByRole("button", { name: /From what's open now/ }));
    fireEvent.click(await screen.findByRole("checkbox", { name: /Figma/ }));
    fireEvent.click(screen.getByRole("button", { name: "Continue with 1 thing" }));
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Design" } });
    fireEvent.click(screen.getByRole("button", { name: "Create bench" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() => expect(lastSaved(calls).map((p) => p.name)).toEqual(["Writing", "Design"]));
    expect(lastSaved(calls)[1].items[0].label).toBe("Figma");
    expect(within(inspector()).getByRole("button", { name: "Design. Rename" })).toBeInTheDocument();
    expect(within(toasts()).getByText("Created Design")).toBeInTheDocument();
  });

  it("lists benches with their keys and health, and selects one", async () => {
    backend({ installed: (a) => a.kind !== "bundleId" || a.id !== "com.tinyspeck.slackmacgap" });
    renderPage();
    await loaded();
    const work = row("Client work");
    expect(work).toHaveAttribute("aria-current", "true");
    expect(work).toHaveTextContent("2 things · 1 display setup");
    expect(await within(work).findByText("c")).toBeInTheDocument();
    expect(screen.getByText("2 benches")).toBeInTheDocument();

    fireEvent.click(row("Writing"));
    expect(within(inspector()).getByRole("button", { name: "Writing. Rename" })).toBeInTheDocument();
    expect(row("Writing")).toHaveAttribute("aria-current", "true");

    const health = await screen.findByRole("button", { name: "1 bench needs attention" });
    fireEvent.click(health);
    expect(within(inspector()).getByRole("button", { name: "Client work. Rename" })).toBeInTheDocument();
    expect(within(inspector()).getByText("Not installed on this Mac")).toBeInTheDocument();
  });

  it("re-reads the displays when the window gets focus, and open windows only once something ran", async () => {
    const calls = backend();
    renderPage();
    await screen.findByRole("heading", { name: "Benches" });
    const before = requests(calls, "displays").length;
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() => expect(requests(calls, "displays").length).toBeGreaterThan(before));
    expect(requests(calls, "openWindows")).toHaveLength(0);
  });

  it("shows a recovered copy and a workspace that needs fixing", async () => {
    backend({ snapshot: { recoveredFrom: "workspaces.toml was damaged.", profileErrors: { work: "Client work could not be read." } } });
    renderPage();
    const notice = await screen.findByText(/Opened the last good copy of your configuration\./);
    expect(notice).toHaveTextContent("Opened the last good copy of your configuration. workspaces.toml was damaged.");
    expect(within(notice).getByText("workspaces.toml", { selector: "code" })).toBeInTheDocument();
    expect(row("Client work")).toHaveTextContent("Needs fixing");
    expect(within(inspector()).getByRole("alert")).toHaveTextContent("Client work could not be read.");
    expect(screen.getByRole("button", { name: "Launch Client work" })).toBeDisabled();
  });

  it.each([
    { file: "benches", profiles: [clientWork] },
    { file: "workspaces", profiles: [clientWork] },
    { file: "benches", profiles: [] },
  ] as const)("edits the listed Bench file ($file)", async ({ file, profiles }) => {
    const calls = backend({ benchFile: file, profiles: [...profiles] });
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "Edit as code" }));
    const editor = await screen.findByRole("dialog", { name: `${file}.toml` });
    const save = within(editor).getByRole("button", { name: "Save" });
    await waitFor(() => expect(save).toBeEnabled());
    fireEvent.click(save);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls).toContainEqual(expect.objectContaining({
      payload: { request: { kind: "readFile", file } },
    }));
    expect(calls).toContainEqual(expect.objectContaining({
      payload: { request: { kind: "saveFile", file, text: "version = 1\n", basedOn: "f1" } },
    }));
  });

  it("keeps Edit as code open when a save is refused because workspaces.toml is broken", async () => {
    const calls = backend({
      snapshot: { recoveredFrom: "workspaces.toml has a mistake on line 3, column 1." },
      refuse: "workspaces.toml has a mistake on line 3, column 1. Fix it in your editor or with Edit as code; Nimble saves nothing to it until then.",
    });
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "Client work. Rename" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Bench name" }), { target: { value: "Client projects" } });
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Bench name" }), { key: "Enter" });
    await waitFor(() => expect(requests(calls, "save")).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("button", { name: "Edit as code" })).toBeEnabled());
    // The refusal under the title shows the file name as code.
    expect(within(inspector()).getAllByText("workspaces.toml", { selector: "code" }).length).toBeGreaterThan(0);
  });

  it("renames in place and refuses a name another bench has", async () => {
    const calls = backend();
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "Client work. Rename" }));
    const input = screen.getByRole("textbox", { name: "Bench name" });

    fireEvent.change(input, { target: { value: " writing " } });
    expect(screen.getByRole("alert")).toHaveTextContent("Another bench is called writing. Choose another name.");
    expect(input).toHaveAttribute("aria-invalid", "true");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(input).toBeInTheDocument();

    fireEvent.change(input, { target: { value: "  " } });
    expect(screen.getByRole("alert")).toHaveTextContent("Give the bench a name.");

    fireEvent.keyDown(input, { key: "Escape" });
    expect(screen.queryByRole("textbox", { name: "Bench name" })).not.toBeInTheDocument();
    expect(requests(calls, "save")).toHaveLength(0);

    fireEvent.click(screen.getByRole("button", { name: "Client work. Rename" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Bench name" }), { target: { value: "Client projects" } });
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Bench name" }), { key: "Enter" });
    await waitFor(() => expect(lastSaved(calls)[0].name).toBe("Client projects"));
    expect(within(inspector()).getByRole("button", { name: "Client projects. Rename" })).toBeInTheDocument();

    // Blurring with the same name saves nothing new.
    fireEvent.click(screen.getByRole("button", { name: "Client projects. Rename" }));
    fireEvent.blur(screen.getByRole("textbox", { name: "Bench name" }));
    expect(requests(calls, "save")).toHaveLength(1);
  });

  it("launches in place, shows progress, then finishes and shows the activity", async () => {
    let now: Activation | null = null;
    let launched = false;
    const calls = backend({
      activation: () => now,
      activate: () => {
        now = running();
        return now;
      },
      activity: () => (launched ? [{ at: Date.now(), mode: "activate", state: "finished", total: 2, done: 2, note: null }] : []),
    });
    renderPage();
    await loaded();
    const launch = await within(inspector()).findByRole("button", { name: "Launch" });
    expect(within(inspector()).getByText("Not launched yet. Launches, switches and rearranges show up here.")).toBeInTheDocument();
    fireEvent.click(launch);

    expect(await screen.findByText("Launching Client work…")).toBeInTheDocument();
    expect(requests(calls, "activate")).toEqual([{ kind: "activate", profileId: "work", folder: "/config", basedOn: "r1" }]);
    const progress = screen.getByRole("region", { name: "Launch progress" });
    expect(within(progress).getByText("Opening…")).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Launch" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Launch Writing" })).toBeDisabled();

    launched = true;
    now = running("finished");
    expect(await screen.findByText("Client work is ready · 2 of 2", undefined, { timeout: 2000 })).toBeInTheDocument();
    expect(await within(inspector()).findByText("2 of 2 opened")).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Launch" })).toBeEnabled();

    fireEvent.click(within(progress).getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("region", { name: "Launch progress" })).not.toBeInTheDocument();
  });

  it("launches from the list and cancels a run", async () => {
    let now: Activation | null = null;
    const calls = backend({
      activation: () => now,
      activate: () => {
        now = running();
        return now;
      },
      cancel: () => {
        now = running("cancelled", { items: [{ id: "figma", label: "Figma", result: { state: "completed" } }, { id: "slack", label: "Slack", result: { state: "cancelled" } }] });
        return now;
      },
    });
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "Launch Client work" }));
    fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    expect(await screen.findByText(/Cancelled · 1 opened, 1 skipped/)).toBeInTheDocument();
    expect(requests(calls, "cancel")).toEqual([{ kind: "cancel", id: 7 }]);
  });

  it("shows a launch that fails to start", async () => {
    backend({
      activate: () => {
        throw new Error("profile changed");
      },
    });
    renderPage();
    await loaded();
    fireEvent.click(await within(inspector()).findByRole("button", { name: "Launch" }));
    expect(await within(inspector()).findByText(/profile changed/)).toBeInTheDocument();
  });

  it("offers Rearrange windows only when this platform has a layout", async () => {
    let now: Activation | null = null;
    const calls = backend({
      activation: () => now,
      restore: () => {
        now = running("running", { mode: "restore" });
        return now;
      },
    });
    renderPage();
    await loaded();
    fireEvent.click(await within(inspector()).findByRole("button", { name: "Rearrange windows" }));
    await waitFor(() => expect(requests(calls, "restore")).toEqual([{ kind: "restore", profileId: "work", folder: "/config", basedOn: "r1" }]));
    expect(await screen.findByText("Rearranging Client work…")).toBeInTheDocument();

    fireEvent.click(row("Writing"));
    expect(within(inspector()).queryByRole("button", { name: "Rearrange windows" })).not.toBeInTheDocument();
  });

  it("switches in place from the inspector", async () => {
    let now: Activation | null = null;
    const calls = backend({
      activation: () => now,
      switch: () => {
        now = running("running", { mode: "switch" });
        return now;
      },
    });
    renderPage();
    await loaded();
    fireEvent.click(await within(inspector()).findByRole("button", { name: "Switch" }));
    await waitFor(() => expect(requests(calls, "switch")).toEqual([{ kind: "switch", profileId: "work", folder: "/config", basedOn: "r1" }]));
    expect(await screen.findByText("Switching to Client work…")).toBeInTheDocument();
  });

  it("suggests an open app that is not in the bench after a run", async () => {
    const calls = backend({
      activation: () => running("finished"),
      open: () => openWindows([
        { id: "w1", app: FIGMA, appName: "Figma", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 50, height: 100 } },
        { id: "w2", app: LINEAR, appName: "Linear", title: "", displayId: "d1", rect: { x: 50, y: 0, width: 50, height: 100 } },
        { id: "w3", app: { kind: "bundleId", id: "com.notion" }, appName: "Notion", title: "", displayId: "d1", rect: { x: 50, y: 0, width: 50, height: 100 } },
      ]),
    });
    renderPage();
    expect(await screen.findByText("is open but isn't in this bench.", { exact: false })).toHaveTextContent("Linear is open");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss suggestion" }));
    expect(screen.getByText("is open but isn't in this bench.", { exact: false })).toHaveTextContent("Notion is open");

    fireEvent.click(screen.getByRole("button", { name: "Add it" }));
    await waitFor(() => expect(lastSaved(calls)[0].items.map((item) => item.label)).toEqual(["Figma", "Slack", "Notion"]));
    expect(within(toasts()).getByText("Added Notion to Client work")).toBeInTheDocument();
    expect(screen.queryByText("is open but isn't in this bench.", { exact: false })).not.toBeInTheDocument();
  });

  it("duplicates from the overflow menu and deletes after confirming", async () => {
    const calls = backend();
    renderPage();
    const more = await screen.findByRole("button", { name: "More for Client work" });
    fireEvent.click(more);
    expect(more).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();

    fireEvent.click(more);
    fireEvent.click(screen.getByRole("menuitem", { name: "Duplicate" }));
    await waitFor(() => expect(lastSaved(calls).map((p) => p.name)).toEqual(["Client work", "Writing", "Client work 2"]));
    expect(within(toasts()).getByText("Duplicated as Client work 2")).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Client work 2. Rename" })).toBeInTheDocument();

    fireEvent.click(row("Client work"));
    fireEvent.click(screen.getByRole("button", { name: "More for Client work" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete…" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Delete Client work? Its Leader Cuts keys stop working.");
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "More for Client work" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete…" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(lastSaved(calls).map((p) => p.name)).toEqual(["Writing", "Client work 2"]));
    expect(within(toasts()).getByText("Deleted Client work")).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Writing. Rename" })).toBeInTheDocument();
  });

  it("marks excluded apps in the inspector and Arrange dialog as the backend says", async () => {
    backend({ excluded: ["com.figma.Desktop"] });
    renderPage();
    await loaded();
    expect(await within(inspector()).findByText("Excluded · not positioned")).toBeInTheDocument();
    fireEvent.click(within(inspector()).getByRole("button", { name: "Adjust…" }));
    const dialog = screen.getByRole("dialog");
    expect(await within(dialog).findByRole("status")).toHaveTextContent(/Figma is excluded/);
  });

  it("says a workspace with no keys can't be undeleted", async () => {
    backend();
    renderPage();
    await loaded();
    fireEvent.click(row("Writing"));
    fireEvent.click(screen.getByRole("button", { name: "More for Writing" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Delete…" }));
    expect(screen.getByRole("alert")).toHaveTextContent("Delete Writing? This can't be undone.");
  });

  it("adds an app, a folder, a website and a command from Add", async () => {
    const calls = backend();
    renderPage();
    const section = await screen.findByRole("region", { name: "What opens" });
    const add = (kind: RegExp) => {
      fireEvent.click(within(section).getByRole("button", { name: "Add" }));
      fireEvent.click(within(section).getByRole("menuitem", { name: kind }));
    };

    add(/App/);
    fireEvent.click(await within(section).findByText("Linear"));
    await waitFor(() => expect(lastSaved(calls)[0].items.map((item) => item.label)).toEqual(["Figma", "Slack", "Linear"]));
    expect(within(toasts()).getByText("Added Linear to Client work")).toBeInTheDocument();

    add(/Folder/);
    fireEvent.click(within(section).getByRole("button", { name: "Choose folder…" }));
    await waitFor(() => expect(within(section).getByLabelText("Folder")).toHaveValue("/Users/me/Projects"));
    fireEvent.click(within(section).getByRole("button", { name: "Add folder" }));
    await waitFor(() => expect(lastItem(calls)?.targets.macos).toEqual({ type: "folder", path: "/Users/me/Projects" }));

    add(/Website/);
    fireEvent.change(within(section).getByLabelText("Address"), { target: { value: "https://linear.app/acme" } });
    fireEvent.click(within(section).getByRole("button", { name: "Add website" }));
    await waitFor(() => expect(lastItem(calls)?.targets.macos).toEqual({ type: "url", url: "https://linear.app/acme" }));

    add(/Command/);
    fireEvent.change(within(section).getByLabelText("Command"), { target: { value: "docker compose up" } });
    fireEvent.click(within(section).getByRole("button", { name: "Add command" }));
    await waitFor(() => expect(lastItem(calls)?.label).toBe("docker compose up"));
    expect(within(section).getByText("6", { selector: ".count" })).toBeInTheDocument();

    // A Close on the adder adds nothing.
    add(/Website/);
    fireEvent.click(within(section).getByRole("button", { name: "Close" }));
    expect(within(section).queryByLabelText("Address")).not.toBeInTheDocument();
  });

  it("removes an item and its placements, and saves a quiet rename", async () => {
    const calls = backend();
    renderPage();
    const section = await screen.findByRole("region", { name: "What opens" });
    fireEvent.click(within(section).getByRole("button", { name: "Remove Figma" }));
    await waitFor(() => expect(lastSaved(calls)[0].items.map((item) => item.label)).toEqual(["Slack"]));
    expect(lastSaved(calls)[0].layouts?.[0].placements).toEqual([]);
    expect(within(toasts()).getByText("Removed Figma")).toBeInTheDocument();

    fireEvent.click(within(section).getByRole("button", { name: "Edit Slack" }));
    fireEvent.change(within(section).getByLabelText("Name"), { target: { value: "Slack chat" } });
    expect(within(inspector()).getByText("saving…")).toBeInTheDocument();
    await waitFor(() => expect(lastSaved(calls)[0].items[0].label).toBe("Slack chat"), { timeout: 2000 });
    expect(await within(inspector()).findByText("changes save as you go")).toBeInTheDocument();
  });

  it("shows why a change is not saved yet", async () => {
    const calls = backend();
    renderPage();
    const section = await screen.findByRole("region", { name: "What opens" });
    fireEvent.click(within(section).getByRole("button", { name: "Edit Slack" }));
    fireEvent.change(within(section).getByLabelText("Name"), { target: { value: "" } });
    expect(await within(inspector()).findByText("not saved yet: Give each thing a name.", undefined, { timeout: 2000 })).toBeInTheDocument();
    expect(requests(calls, "save")).toHaveLength(0);
  });

  it("shows a failed save", async () => {
    const calls = mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind === "load") return { folder: "/config", revision: "r1", recoveredFrom: null, config: { profiles: [writing] }, profileErrors: {} };
        if (request.kind === "save") throw new Error("changed outside Nimble");
        if (request.kind === "displays") return { platform: "macos", displays: [], wayland: false, unavailable: null };
        if (request.kind === "openWindows") throw new Error("no windows");
        if (request.kind === "activation") throw new Error("status down");
        if (request.kind === "activity") throw new Error("no activity");
        throw new Error(`Unexpected ${request.kind}`);
      },
      leader_request: ({ request }) => {
        if (request.kind === "load") throw new Error("no leaders");
        throw new Error("no status");
      },
    });
    renderPage();
    await loaded();
    expect(await within(inspector()).findByText(/status down/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Writing. Rename" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Bench name" }), { target: { value: "Prose" } });
    fireEvent.blur(screen.getByRole("textbox", { name: "Bench name" }));
    expect(await within(inspector()).findByText(/^not saved: .*changed outside Nimble/)).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Writing. Rename" })).toBeInTheDocument();
    expect(requests(calls, "load").length).toBeGreaterThanOrEqual(2);
    expect(within(inspector()).getByRole("button", { name: "Add to Leader Cuts" })).toBeDisabled();
  });

  it("captures and updates window positions from what's open", async () => {
    let open: () => OpenWindows = () => openWindows();
    const calls = backend({ open: () => open() });
    renderPage();
    const windows = await screen.findByRole("region", { name: "Windows" });
    expect(within(windows).getByText("1 window placed on Built-in")).toBeInTheDocument();
    expect(within(windows).getByRole("tab", { name: /Built-in/ })).toHaveAttribute("aria-selected", "true");

    open = () => ({ ...openWindows(), available: false, reason: "Grant Accessibility first." });
    fireEvent.click(within(windows).getByRole("button", { name: "Update from what's open" }));
    expect(await within(toasts()).findByText("Grant Accessibility first.")).toBeInTheDocument();

    open = () => openWindows([]);
    fireEvent.click(within(windows).getByRole("button", { name: "Update from what's open" }));
    expect(await screen.findByText("No windows are open.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save chosen windows" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));

    open = () => {
      throw new Error("capture failed");
    };
    fireEvent.click(within(windows).getByRole("button", { name: "Update from what's open" }));
    expect(await within(toasts()).findByText(/capture failed/)).toBeInTheDocument();

    open = () => openWindows([
      { id: "w1", app: FIGMA, appName: "Figma", title: "", displayId: "d1", rect: { x: 0, y: 0, width: 60, height: 100 } },
      { id: "w2", app: SLACK, appName: "Slack", title: "", displayId: "d1", rect: { x: 60, y: 0, width: 40, height: 100 } },
    ]);
    fireEvent.click(within(windows).getByRole("button", { name: "Update from what's open" }));
    expect(await screen.findByRole("checkbox", { name: /Figma/ })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: /Slack/ })).toBeChecked();
    fireEvent.click(screen.getByRole("button", { name: "Save chosen windows" }));
    expect(await within(toasts()).findByText("Saved 2 chosen windows")).toBeInTheDocument();
    await waitFor(() => expect(lastSaved(calls)[0].layouts?.[0].placements.map((p) => p.rect.width)).toEqual([60, 40]));

    fireEvent.click(row("Writing"));
    const empty = screen.getByRole("region", { name: "Windows" });
    expect(within(empty).getByText("No layout yet, so windows open wherever their apps put them.")).toBeInTheDocument();
    open = () => openWindows();
    fireEvent.click(within(empty).getByRole("button", { name: "Capture from what's open" }));
    expect(await screen.findByRole("checkbox", { name: /Figma/ })).not.toBeChecked();
    expect(screen.getByRole("button", { name: "Save chosen windows" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  });

  it("saves workspace edits, landing and opt-in capture without touching unticked windows", async () => {
    const untouched = { ...desk.placements[0], id: "p2", itemId: "slack", desk: "Mail" };
    const calls = backend({ profiles: [{ ...clientWork, landingDesk: "Old", layouts: [{ ...desk, placements: [...desk.placements, untouched] }] }], open: () => openWindows([
      { ...openWindows().windows[0], assignment: { state: "managed", desk: "Code", order: 0 } },
      { ...openWindows().windows[0], id: "w2", app: SLACK, appName: "Slack", title: "Chat", assignment: { state: "skipped", reason: "Unmanaged window" } },
    ]) });
    renderPage();
    expect(await screen.findByText("Workspace “Old” is no longer configured.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Landing workspace"), { target: { value: "Code" } });
    await waitFor(() => expect(lastSaved(calls)[0].landingDesk).toBe("Code"));
    fireEvent.change(screen.getByLabelText("Figma workspace"), { target: { value: "Mail" } });
    await waitFor(() => expect(lastSaved(calls)[0].layouts![0].placements[0].desk).toBe("Mail"));
    fireEvent.change(screen.getByLabelText("Figma workspace"), { target: { value: "" } });
    await waitFor(() => expect(lastSaved(calls)[0].layouts![0].placements[0].desk).toBeNull());
    fireEvent.click(screen.getByRole("button", { name: "Update from what's open" }));
    const row = await screen.findByRole("checkbox", { name: /Slack/ });
    expect(row).toBeChecked();
    fireEvent.click(row);
    fireEvent.click(screen.getByLabelText("Capture workspace and order"));
    expect(screen.getByText("Code · position 1")).toBeInTheDocument();
    expect(screen.getByText("Unmanaged window")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save chosen windows" }));
    await waitFor(() => expect(lastSaved(calls)[0].layouts![0].placements[0].desk).toBe("Code"));
    expect(lastSaved(calls)[0].layouts![0].placements[1]).toEqual(untouched);
    expect(lastSaved(calls)[0].landingDesk).toBe("Code");
    fireEvent.change(screen.getByLabelText("Landing workspace"), { target: { value: "" } });
    await waitFor(() => expect(lastSaved(calls)[0].landingDesk).toBeNull());
  });

  it("opens the arrange dialog from Adjust…", async () => {
    backend();
    renderPage();
    fireEvent.click(await screen.findByRole("button", { name: "Adjust…" }));
    const dialog = screen.getByRole("dialog", { name: "Client work" });
    expect(within(dialog).getByText("Changes save as you go.")).toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("shows the Leader Cuts keys and adds one at a free key", async () => {
    resetSettings({ autosave: false });
    backend();
    const { onShowLeader } = renderPage();
    const cuts = await screen.findByRole("region", { name: "Leader Cuts" });
    expect(await within(cuts).findByText("launches it")).toBeInTheDocument();
    expect(within(cuts).getByText("Keys that reach this bench.")).toBeInTheDocument();
    fireEvent.click(within(cuts).getByRole("button", { name: "Show" }));
    expect(onShowLeader).toHaveBeenCalledWith({ leaderId: "main", keys: ["c"] });

    expect(screen.queryByRole("region", { name: "Unsaved changes" })).not.toBeInTheDocument();
    fireEvent.click(within(cuts).getByRole("button", { name: "Add to Leader Cuts" }));
    expect(within(cuts).getByText("Pick a free key · l is suggested")).toBeInTheDocument();
    expect(within(cuts).getByRole("button", { name: "c" })).toBeDisabled();
    fireEvent.click(within(cuts).getByRole("button", { name: "Use l" }));

    expect(await screen.findByRole("region", { name: "Unsaved changes" })).toHaveTextContent("Unsaved changes to Leader Cuts");
    expect(within(toasts()).getByText("⌃Space then l launches Client work. Save Leader Cuts to keep it.")).toBeInTheDocument();
    expect(within(cuts).getAllByText("launches it")).toHaveLength(2);
    resetSettings();
  });

  it("saves a key added with autosave on, without the save bar", async () => {
    resetSettings();
    const calls = backend();
    renderPage();
    const cuts = await screen.findByRole("region", { name: "Leader Cuts" });
    await within(cuts).findByText("launches it");
    fireEvent.click(within(cuts).getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.click(within(cuts).getByRole("button", { name: "Use l" }));

    expect(within(toasts()).getByText("⌃Space then l launches Client work.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Unsaved changes" })).not.toBeInTheDocument();
    const leaderSaves = () => calls.filter(({ cmd, payload }) => cmd === "leader_request" && (payload as { request: { kind: string } }).request.kind === "saveConfig");
    await waitFor(() => expect(leaderSaves()).toHaveLength(1), { timeout: 2000 });
    expect(screen.queryByRole("region", { name: "Unsaved changes" })).not.toBeInTheDocument();
  });

  it("shows what blocks autosave in the save bar", async () => {
    resetSettings();
    const stale: Leader = { ...mainLeader, items: [...mainLeader.items, { type: "workspace", key: "g", label: "Launch Gone", profileId: "gone", mode: "activate" }] };
    const calls = backend({ leaders: [stale] });
    renderPage();
    const cuts = await screen.findByRole("region", { name: "Leader Cuts" });
    await within(cuts).findByText("launches it");
    fireEvent.click(within(cuts).getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.click(within(cuts).getByRole("button", { name: "Use l" }));

    const bar = await screen.findByRole("region", { name: "Unsaved changes" });
    expect(within(bar).getByRole("alert")).toHaveTextContent("Launch Gone");
    expect(within(bar).getByRole("button", { name: "Save" })).toBeDisabled();
    await act(() => new Promise((resolve) => setTimeout(resolve, 900)));
    expect(calls.some(({ cmd, payload }) => cmd === "leader_request" && (payload as { request: { kind: string } }).request.kind === "saveConfig")).toBe(false);
  });
});
