import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { unavailableTargets } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type {
  Activation,
  Displays,
  Profile,
  WorkspaceRequest,
  WorkspaceResults,
  WorkspaceSnapshot,
} from "./api";
import WorkspacePage from "./WorkspacePage";

const work: Profile = {
  id: "work",
  name: "Work",
  items: [
    { id: "browser", label: "Browser", targets: unavailableTargets() },
    { id: "script", label: "Startup command", targets: unavailableTargets() },
  ],
};

const defaultDisplays: Displays = {
  platform: "linux",
  displays: [
    { id: "eDP-1", name: "Laptop", workArea: { x: 0, y: 0, width: 1440, height: 900 }, primary: true },
    { id: "DP-1", name: "Desk Monitor", workArea: { x: 1440, y: 0, width: 2560, height: 1440 }, primary: false },
  ],
  wayland: false,
  unavailable: null,
};

const initial = (...profiles: Profile[]): WorkspaceSnapshot => ({
  folder: "/config",
  revision: "r1",
  recoveredFrom: null,
  profileErrors: {},
  config: { profiles },
});

type WorkspaceFixture = (args: { request: WorkspaceRequest }) => WorkspaceResults[WorkspaceRequest["kind"]] | undefined;

function backend(
  first = initial(),
  overrides: WorkspaceFixture = () => undefined,
  displays: Displays = defaultDisplays,
) {
  let current = first;
  let trusted = false;
  const calls = mockCommands({
    runtime_request: ({ request }) => {
      if (request.kind === "platform") return displays.platform;
      if (request.kind === "isTrusted") return trusted;
      if (request.kind === "setTrust") {
        trusted = request.trusted;
        return trusted;
      }
      throw new Error(`Unexpected runtime request ${request.kind}`);
    },
    workspace_request: ({ request }) => {
      const result = overrides({ request });
      if (result !== undefined) return result;
      if (request.kind === "load") return current;
      if (request.kind === "displays") return displays;
      if (request.kind === "activation") return null;
      if (request.kind === "save") {
        current = { ...current, revision: `${current.revision}+`, config: request.config };
        return current;
      }
      throw new Error(`Unexpected workspace request ${request.kind}`);
    },
  });
  return { calls, replace: (next: WorkspaceSnapshot) => { current = next; } };
}

const button = (name: string) => screen.getByRole("button", { name });
const change = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

async function openNew() {
  await waitFor(() => expect(button("New profile")).toBeEnabled());
  fireEvent.click(button("New profile"));
}

describe("WorkspacePage", () => {
  it("creates a profile with portable targets, then edits and deletes it", async () => {
    const { calls } = backend();
    render(<WorkspacePage />);
    expect(await screen.findByText("No profiles yet.")).toBeInTheDocument();
    await openNew();
    expect(button("Save profile")).toBeDisabled();
    change("Profile name", " Work ");
    fireEvent.click(button("Add item"));
    expect(screen.getByText("Enter a name for item 1.")).toBeInTheDocument();
    change("Item name", "Project folder");
    change("Type", "folder");
    expect(button("Save profile")).toBeDisabled();
    change("Folder", "/project");
    const targetTabs = screen.getByRole("tablist", { name: "Platform" });
    fireEvent.click(within(targetTabs).getByRole("tab", { name: "Windows" }));
    change("Type", "folder");
    change("Folder", "C:\\project");
    fireEvent.click(button("Save profile"));
    expect(await screen.findByRole("heading", { name: "Work" })).toBeInTheDocument();
    expect(calls.find(({ payload }) => (payload && "request" in payload ? (payload.request as WorkspaceRequest).kind : undefined) === "save")?.payload).toMatchObject({
      request: {
        folder: "/config", basedOn: "r1", config: { profiles: [{
          name: "Work",
          items: [{
            label: "Project folder",
            targets: {
              linux: { type: "folder", path: "/project" },
              windows: { type: "folder", path: "C:\\project" },
              macos: { type: "unavailable" },
            },
          }],
        }] },
      },
    });
    await waitFor(() => expect(button("Edit Work")).toBeEnabled());
    fireEvent.click(button("Edit Work"));
    fireEvent.click(button("Project folder"));
    expect(screen.queryByLabelText("Item name")).toBeNull();
    fireEvent.click(button("Remove Project folder"));
    change("Profile name", "Project");
    fireEvent.click(button("Save profile"));
    expect(await screen.findByRole("heading", { name: "Project" })).toBeInTheDocument();
    expect(button("Activate Project")).toBeDisabled();

    await waitFor(() => expect(button("Delete Project")).toBeEnabled());
    fireEvent.click(button("Delete Project"));
    fireEvent.click(button("Keep profile"));
    expect(screen.getByRole("heading", { name: "Project" })).toBeInTheDocument();
    fireEvent.click(button("Delete Project"));
    fireEvent.click(button("Delete profile"));
    expect(await screen.findByText("Profile deleted.")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Project" })).toBeNull();
  });

  it("edits monitor-aware display setups, placements, presets, and Wayland commands", async () => {
    const { calls } = backend();
    render(<WorkspacePage />);
    await openNew();
    change("Profile name", "Desk");
    fireEvent.click(button("Add item"));
    change("Item name", "Editor");
    change("Type", "app");
    change("Desktop entry ID", "org.example.Editor");

    // Capture connected displays into a topology and add a placement.
    fireEvent.click(button("Use connected displays"));
    expect(screen.getByRole("tab", { name: "Laptop + Desk Monitor" })).toBeInTheDocument();
    // Clicking again selects the existing topology without duplicating it.
    fireEvent.click(button("Use connected displays"));
    expect(screen.getAllByRole("tab", { name: "Laptop + Desk Monitor" })).toHaveLength(1);

    fireEvent.click(button("Add placement"));
    change("Window title (optional)", "Main");
    change("Display target", "DP-1");
    fireEvent.click(button("Right half"));
    expect(screen.getByLabelText("Left (%)")).toHaveValue(50);
    change("Top (%)", "10");
    change("Width (%)", "40");
    change("Height (%)", "80");

    // Click the placement inside the visual canvas to highlight it.
    const canvas = screen.getByLabelText("Display layout preview");
    fireEvent.click(within(canvas).getByRole("button", { name: "Editor — Main" }));

    // Add a second manual display setup and switch back, then remove it.
    change("Display ID", "HDMI-2");
    change("Display label", "Projector");
    fireEvent.click(button("New setup"));
    expect(screen.getByRole("tab", { name: "Projector" })).toBeInTheDocument();
    fireEvent.click(button("Remove setup"));
    expect(screen.queryByRole("tab", { name: "Projector" })).toBeNull();

    // Configure and trust a Wayland compositor command.
    fireEvent.click(button("Add Wayland command"));
    change("Wayland program", "swaymsg");
    change("Wayland arguments, one per line", "[app_id=editor]\nmove position 0 0");
    change("Wayland working folder", "/home/user");
    change("Wayland environment, one NAME=value per line", "SWAYSOCK=/tmp/sway");
    change("Wayland timeout (ms)", "5000");
    change("Wayland output kept (bytes)", "4096");
    fireEvent.click(screen.getByLabelText("Trust Wayland command"));
    await waitFor(() => expect(screen.getByLabelText("Trust Wayland command")).toBeChecked());

    // Refresh displays button sends another displays query.
    const displayQueries = () =>
      calls.filter(
        ({ cmd, payload }) =>
          cmd === "workspace_request" &&
          (payload && "request" in payload ? (payload.request as WorkspaceRequest).kind : undefined) === "displays",
      ).length;
    const queriedBefore = displayQueries();
    fireEvent.click(button("Refresh displays"));
    await waitFor(() => expect(displayQueries()).toBe(queriedBefore + 1));

    fireEvent.click(button("Save profile"));
    expect(await screen.findByRole("heading", { name: "Desk" })).toBeInTheDocument();
    expect(screen.getByText("1 display layout · Wayland command")).toBeInTheDocument();
    expect(button("Restore layout for Desk")).toBeEnabled();

    const saveCall = calls.find(
      ({ payload }) => (payload && "request" in payload ? (payload.request as WorkspaceRequest).kind : undefined) === "save",
    );
    expect(saveCall?.payload).toMatchObject({
      request: {
        config: {
          profiles: [
            {
              name: "Desk",
              layouts: [
                {
                  platform: "linux",
                  displays: ["eDP-1", "DP-1"],
                  placements: [
                    {
                      title: "Main",
                      displayId: "DP-1",
                      rect: { x: 50, y: 10, width: 40, height: 80 },
                    },
                  ],
                },
              ],
              waylandCommand: {
                mode: "argv",
                program: "swaymsg",
                args: ["[app_id=editor]", "move position 0 0"],
                cwd: "/home/user",
                env: [{ name: "SWAYSOCK", value: "/tmp/sway" }],
                timeoutMs: 5000,
                maxOutputBytes: 4096,
              },
            },
          ],
        },
      },
    });
  });

  it("supports switching layout platform tabs, manual displays, shell Wayland command, and removing placements", async () => {
    backend();
    render(<WorkspacePage />);
    await openNew();
    change("Profile name", "Cross");
    fireEvent.click(button("Add item"));
    change("Item name", "Notes");
    change("Type", "app");
    change("Desktop entry ID", "org.example.Notes");

    const layoutTabs = screen.getByRole("tablist", { name: "Layout platform" });
    fireEvent.click(within(layoutTabs).getByRole("tab", { name: "macOS" }));
    expect(screen.getByText(/Add an Application item for macOS/)).toBeInTheDocument();

    fireEvent.click(within(layoutTabs).getByRole("tab", { name: "Linux" }));
    change("Display ID", "DP-1");
    fireEvent.click(button("Add display setup"));
    change("Display ID", "HDMI-1");
    fireEvent.click(button("Add display to setup"));
    fireEvent.click(button("Add placement"));
    fireEvent.click(button("Remove placement 1"));
    expect(screen.getByText("0 placements in this setup")).toBeInTheDocument();

    fireEvent.click(button("Add Wayland command"));
    change("Wayland command mode", "shell");
    change("Wayland script", "hyprctl dispatch focuswindow title:Notes");
    fireEvent.click(button("Remove Wayland command"));
    expect(screen.queryByLabelText("Wayland script")).toBeNull();
  });

  it("restores layouts and displays capability notices, fallback displays, and skipped placements", async () => {
    const profile: Profile = {
      id: "desk",
      name: "Desk",
      items: [
        {
          id: "editor",
          label: "Editor",
          targets: {
            ...unavailableTargets(),
            linux: { type: "app", app: { kind: "desktopId", id: "org.example.Editor" } },
          },
        },
      ],
      layouts: [
        {
          platform: "linux",
          displays: ["eDP-1", "DP-1"],
          placements: [
            { id: "p1", itemId: "editor", title: "", displayId: "DP-1", rect: { x: 0, y: 0, width: 50, height: 100 } },
          ],
        },
      ],
      waylandCommand: null,
    };

    const waylandDisplays: Displays = {
      platform: "linux",
      displays: [],
      wayland: true,
      unavailable: "Native window placement is unavailable on Wayland. Configure a trusted compositor command to arrange windows.",
    };

    let progress: Activation | null = null;
    const { calls } = backend(
      initial(profile),
      ({ request }) => {
        if (request.kind === "restore") {
          progress = {
            id: 2,
            profileName: "Desk",
            mode: "restore",
            state: "finished",
            layout: {
              state: "partial",
              message: "Closest saved layout restored partially: 1 on a fallback display, 1 skipped.",
            },
            items: [
              {
                id: "editor",
                label: "Editor",
                result: { state: "reused" },
                placements: [
                  { state: "fallback", message: "Saved display disconnected. Window restored on Laptop." },
                  { state: "skipped", message: "Several windows match. Set a unique, exact window title in the profile." },
                ],
              },
            ],
          };
          return { ...progress, state: "running" };
        }
        if (request.kind === "activation") return progress;
        return undefined;
      },
      waylandDisplays,
    );

    render(<WorkspacePage />);
    expect(await screen.findByText("Wayland session")).toBeInTheDocument();
    expect(screen.getByText(/Native window placement is unavailable on Wayland/)).toBeInTheDocument();

    fireEvent.click(button("Restore layout for Desk"));
    const region = await screen.findByRole("region", { name: "Activation progress" });
    expect(await within(region).findByText("Layout restored partially.")).toBeInTheDocument();
    expect(within(region).getByText(/Saved display disconnected/)).toBeInTheDocument();
    expect(within(region).getByText(/Several windows match/)).toBeInTheDocument();
    expect(calls).toContainEqual({
      cmd: "workspace_request",
      payload: { request: { kind: "restore", profileId: "desk", folder: "/config", basedOn: "r1" } },
    });
  });

  it("rejects duplicate profile names and lets the user cancel editing", async () => {
    backend(initial(work));
    render(<WorkspacePage />);
    await openNew();
    change("Profile name", " work ");
    expect(screen.getByText("A profile with this name already exists.")).toBeInTheDocument();
    expect(button("Save profile")).toBeDisabled();
    fireEvent.click(button("Cancel editing"));
    expect(screen.queryByRole("form", { name: "Profile editor" })).toBeNull();
  });

  it("keeps unsaved changes when the configuration folder changes", async () => {
    const { replace } = backend(initial(work));
    render(<WorkspacePage />);
    await waitFor(() => expect(button("Edit Work")).toBeEnabled());
    fireEvent.click(button("Edit Work"));
    change("Profile name", "Unsaved");
    replace({ ...initial(), folder: "/other" });
    await act(() => emit(CONFIG_CHANGED_EVENT, { revision: "r1" }));
    expect(screen.getByLabelText("Profile name")).toHaveValue("Unsaved");
    expect(button("Save profile")).toBeDisabled();
    expect(screen.getByRole("alert")).toHaveTextContent("The configuration changed while you were editing.");
    fireEvent.click(button("Cancel editing"));
    expect(screen.getByText("No profiles yet.")).toBeInTheDocument();
  });

  it("keeps an edit when the save reply arrives after the folder switches", async () => {
    const { replace } = backend(initial(work), ({ request }) => {
      if (request.kind !== "save") return undefined;
      replace({ ...initial(), folder: "/other" });
      return { ...initial(...request.config.profiles), revision: "saved" };
    });
    render(<WorkspacePage />);
    fireEvent.click(await screen.findByRole("button", { name: "Edit Work" }));
    change("Profile name", "Keep this draft");
    fireEvent.click(button("Save profile"));
    expect(await screen.findByText("The active configuration changed before the save could be confirmed.")).toBeInTheDocument();
    expect(screen.getByLabelText("Profile name")).toHaveValue("Keep this draft");
    expect(screen.queryByText("Profile saved.")).toBeNull();
  });

  it("leaves other profiles usable and lets the user remove an invalid profile", async () => {
    const broken = { ...work, id: "broken", name: "Broken" };
    backend({ ...initial(work, broken), profileErrors: { broken: "Enter a URL with a scheme." } });
    render(<WorkspacePage />);
    expect(await screen.findByText("Enter a URL with a scheme.")).toBeInTheDocument();
    expect(button("Activate Work")).toBeEnabled();
    expect(button("Activate Broken")).toBeDisabled();
    fireEvent.click(button("Edit Broken"));
    expect(screen.getByLabelText("Profile name")).toHaveValue("Broken");
    fireEvent.click(button("Cancel editing"));
    fireEvent.click(button("Delete Broken"));
    fireEvent.click(button("Delete profile"));
    expect(await screen.findByText("Profile deleted.")).toBeInTheDocument();
    expect(button("Activate Work")).toBeEnabled();
  });

  it("shows a save conflict that occurred before the window saw the outside change", async () => {
    backend(initial(work), ({ request }) => {
      if (request.kind === "save") throw new Error("The configuration changed outside Gimbal.");
      return undefined;
    });
    render(<WorkspacePage />);
    await waitFor(() => expect(button("Edit Work")).toBeEnabled());
    fireEvent.click(button("Edit Work"));
    change("Profile name", "My changes");
    fireEvent.click(button("Save profile"));
    expect(await screen.findByRole("alert")).toHaveTextContent("The configuration changed outside Gimbal.");
    expect(screen.getByLabelText("Profile name")).toHaveValue("My changes");
  });

  it("can reload after a failed configuration read and show recovery", async () => {
    let loading = false;
    backend(initial(), ({ request }) => {
      if (request.kind !== "load") return undefined;
      if (!loading) throw new Error("Could not load profiles");
      return { ...initial(), recoveredFrom: "Invalid configuration" };
    });
    render(<WorkspacePage />);
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not load profiles");
    loading = true;
    fireEvent.click(button("Reload profiles"));
    expect(await screen.findByText("Opened workspace profiles from the last good configuration.")).toBeInTheDocument();
    fireEvent.focus(window);
    await waitFor(() => expect(screen.getByText("No profiles yet.")).toBeInTheDocument());
  });

  it("activates a saved ID and shows item failures, without retrying", async () => {
    let progress: Activation | null = null;
    const items: Activation["items"] = work.items.map(({ id, label }) => ({ id, label, result: { state: "pending" } }));
    const { calls } = backend(initial(work), ({ request }) => {
      if (request.kind === "activate") {
        const running: Activation = { id: 1, profileName: "Work", state: "running", items };
        progress = {
          ...running,
          state: "finished",
          items: [
            { ...items[0], result: { state: "reused" } },
            { ...items[1], result: { state: "failed", reason: "Trust this command." } },
          ],
        };
        return running;
      }
      if (request.kind === "activation") return progress;
      return undefined;
    });
    render(<WorkspacePage />);
    fireEvent.click(await screen.findByRole("button", { name: "Activate Work" }));
    const region = await screen.findByRole("region", { name: "Activation progress" });
    expect(await within(region).findByText("Activation finished with issues.")).toBeInTheDocument();
    expect(within(region).getByText("Already running")).toBeInTheDocument();
    expect(within(region).getByText("Trust this command.")).toBeInTheDocument();
    const activations = calls.filter(({ payload }) => (payload && "request" in payload ? (payload.request as WorkspaceRequest).kind : undefined) === "activate");
    expect(activations).toEqual([{
      cmd: "workspace_request",
      payload: { request: { kind: "activate", profileId: "work", folder: "/config", basedOn: "r1" } },
    }]);
  });

  it("recovers an active job, prevents overlap, and cancels its remaining items", async () => {
    let progress: Activation = {
      id: 12, state: "running", profileName: "Work",
      items: [
        { id: "browser", label: "Browser", result: { state: "running" } },
        { id: "script", label: "Startup command", result: { state: "pending" } },
      ],
    };
    const { calls } = backend(initial(work), ({ request }) => {
      if (request.kind === "activation") return progress;
      if (request.kind === "cancel") {
        progress = {
          ...progress, state: "cancelled",
          items: [
            { ...progress.items[0], result: { state: "handedOff" } },
            { ...progress.items[1], result: { state: "cancelled" } },
          ],
        };
        return { ...progress, state: "cancelling" };
      }
      return undefined;
    });
    render(<WorkspacePage />);
    const cancel = await screen.findByRole("button", { name: "Cancel activation" });
    expect(button("Activate Work")).toBeDisabled();
    fireEvent.click(cancel);
    expect(await screen.findByText("Activation cancelled.")).toBeInTheDocument();
    expect(screen.getByText("Skipped after cancellation")).toBeInTheDocument();
    expect(button("Activate Work")).toBeEnabled();
    expect(calls).toContainEqual({ cmd: "workspace_request", payload: { request: { kind: "cancel", id: 12 } } });
  });

  it("shows an activation request failure", async () => {
    backend(initial(work), ({ request }) => {
      if (request.kind === "activate") throw new Error("This workspace profile could not be found.");
      return undefined;
    });
    render(<WorkspacePage />);
    fireEvent.click(await screen.findByRole("button", { name: "Activate Work" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("This workspace profile could not be found.");
  });

  it("shows a successful activation following a previous page reload", async () => {
    const progress: Activation = {
      id: 3, state: "finished", profileName: "Work",
      items: [{ id: "command", label: "Command", result: { state: "completed" } }],
      layout: { state: "restored", message: "Restored 1 window." },
    };
    backend(initial(work), ({ request }) => request.kind === "activation" ? progress : undefined);
    render(<WorkspacePage />);
    expect(await screen.findByText("Activation finished.")).toBeInTheDocument();
    expect(screen.getByText("Completed")).toBeInTheDocument();
    expect(screen.getByText("Restored 1 window.")).toBeInTheDocument();
  });

  it("reports failed restore outcomes clearly", async () => {
    const progress: Activation = {
      id: 4,
      mode: "restore",
      state: "finished",
      profileName: "Work",
      items: [],
      layout: { state: "failed", message: "This command is not trusted yet." },
    };
    backend(initial(work), ({ request }) => (request.kind === "activation" ? progress : undefined));
    render(<WorkspacePage />);
    expect(await screen.findByText("Layout could not be restored.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("This command is not trusted yet.");
  });

  it("follows an activation started from a leader menu without starting another", async () => {
    let progress: Activation | null = null;
    const { calls } = backend(initial(work), ({ request }) => (request.kind === "activation" ? progress : undefined));
    render(<WorkspacePage />);
    await screen.findByRole("button", { name: "Activate Work" });
    progress = {
      id: 9, state: "running", profileName: "Work",
      items: [{ id: "browser", label: "Browser", result: { state: "running" } }],
    };
    await act(() => emit("workspace://activation"));
    expect(await screen.findByRole("button", { name: "Cancel activation" })).toBeInTheDocument();
    expect(button("Activate Work")).toBeDisabled();
    expect(calls.some(({ payload }) => (payload && "request" in payload ? (payload.request as WorkspaceRequest).kind : undefined) === "activate")).toBe(false);
  });
});
