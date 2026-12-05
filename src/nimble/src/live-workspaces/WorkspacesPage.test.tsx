import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { mockCommands } from "../test/mockCommands";
import WorkspacesPage from "./WorkspacesPage";
import type { NamedWorkspace, WorkspaceEdit, WorkspaceSnapshot } from "./api";

const first: NamedWorkspace = {
  name: "Code", color: null, display: "HISENSE", enter: [], leave: [],
  keys: [{ chord: "Alt+1", scope: "direct", command: "workspace-switch Code" }],
  benches: [{ name: "Morning", landing: true, placements: 2 }], commands: ["Leader Cut Main › W › 1"],
};
const second: NamedWorkspace = {
  name: "Mail", color: "#123456", display: "DELL", enter: [], leave: [], keys: [], benches: [], commands: [],
};
const builtin = { id: "built-in-uuid", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 100, height: 80 } };
const initial: WorkspaceSnapshot = {
  folder: "/test/nimble", revision: "r1", upgraded: false, upgradeError: null, problem: null, notice: null, benches: ["Inbox zero", "Morning"],
  workspaces: [], overlay: "", tiling: null, leaderKeys: [],
  status: { ownership: "disabled", permission: true, displays: [builtin] },
};

function backend(workspaces: NamedWorkspace[] = [], overrides: Partial<WorkspaceSnapshot> = {}) {
  let value = { ...initial, workspaces, ...overrides };
  let fail: string | null = null;
  const edits = vi.fn((edit: WorkspaceEdit) => {
    if (fail) throw fail;
    const rows = [...value.workspaces];
    const index = rows.findIndex((row) => "name" in edit && row.name === edit.name);
    switch (edit.kind) {
      case "create":
        rows.splice(edit.position, 0, { ...edit, enter: [], leave: [], keys: [], benches: [], commands: [] });
        break;
      case "rename":
        rows[index] = { ...rows[index], name: edit.target };
        break;
      case "remove":
        rows.splice(index, 1);
        break;
      case "reorder":
        rows.splice(edit.position, 0, rows.splice(index, 1)[0]);
        break;
      case "color":
        rows[index] = { ...rows[index], color: edit.color };
        break;
      case "layout":
        rows[index] = { ...rows[index], layout: edit.layout };
        break;
      case "display":
        rows[index] = { ...rows[index], display: edit.display };
        break;
      case "addAction":
        rows[index] = { ...rows[index], [edit.trigger]: [...rows[index][edit.trigger], edit.action] };
        break;
      case "reorderAction": {
        const list = [...rows[index][edit.trigger]];
        list.splice(edit.to, 0, list.splice(edit.from, 1)[0]);
        rows[index] = { ...rows[index], [edit.trigger]: list };
        break;
      }
      case "removeAction": {
        const list = [...rows[index][edit.trigger]];
        list.splice(edit.index, 1);
        rows[index] = { ...rows[index], [edit.trigger]: list };
        break;
      }
    }
    value = { ...value, workspaces: rows, revision: "r2" };
  });
  const calls = mockCommands({
    live_workspace_request: ({ request }) => {
      switch (request.kind) {
        case "load": return value;
        case "status": return value.status;
        case "edit":
          edits(request.edit);
          return value;
        case "manage":
          value = { ...value, status: { ...value.status, ownership: "manager", enabled: true, paused: request.action === "pause" } };
          return value;
        case "runHook":
          return { at: 1, ok: true, code: 0, message: null };
        case "recordKeys":
          return null;
      }
    },
    workspace_request: ({ request }) => {
      if (request.kind === "apps") {
        return [{ name: "Spotify", app: { kind: "bundleId", id: "com.spotify.client" } }];
      }
      if (request.kind === "appRules") {
        return { folder: "/test/nimble", revision: "r1", problem: null, float: [], exclude: [], pendingReleases: [], problems: [] };
      }
      return [];
    },
  });
  return {
    calls, edits, reject: (error: string) => { fail = error; },
    replaceWorkspaces: (workspaces: NamedWorkspace[]) => { value = { ...value, workspaces }; },
  };
}

const button = (name: string) => screen.getByRole("button", { name });
const list = () => screen.getByRole("listbox", { name: "Workspaces" });
const openWorkspace = async (name: string) => fireEvent.click(await screen.findByRole("option", { name: new RegExp(name) }));

describe("Workspaces", () => {
  beforeEach(() => localStorage.clear());

  it("starts empty, can turn on management with zero Workspaces, and creates through a keyboard form", async () => {
    const { calls, edits } = backend();
    render(<ToastProvider><WorkspacesPage /></ToastProvider>);
    expect(await screen.findByText("No Workspaces yet")).toBeVisible();
    expect(screen.getByText("With no Workspaces, each display tiles as one group.")).toBeVisible();
    fireEvent.click(button("Turn on"));
    expect(await screen.findByText("Managing windows", { exact: false })).toBeVisible();
    fireEvent.click(button("Pause"));
    expect(await screen.findByText("Paused", { exact: false })).toBeVisible();
    fireEvent.click(button("Resume"));
    const create = () => screen.getAllByRole("button", { name: "New Workspace" })[0];
    await waitFor(() => expect(create()).toBeEnabled());
    fireEvent.click(create());
    const dialog = screen.getByRole("dialog", { name: "New Workspace" });
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    expect(name).toHaveFocus();
    expect(button("Create")).toBeDisabled();
    fireEvent.change(name, { target: { value: "  Design  " } });
    fireEvent.click(button("Blue"));
    fireEvent.click(button("Auto"));
    fireEvent.change(screen.getByLabelText("Display"), { target: { value: "built-in" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "No keys for now" }));
    fireEvent.submit(name.closest("form")!);
    expect(await screen.findByRole("option", { name: /Design/ })).toBeVisible();
    expect(screen.getByText("Created Design")).toBeVisible();
    expect(edits).toHaveBeenCalledWith({ kind: "create", name: "Design", display: "built-in", color: null, position: 0 });
    expect(calls).toContainEqual({ cmd: "live_workspace_request", payload: { request: { kind: "manage", action: "enable" } } });
  });

  it("uses one list Tab stop, opens with Enter and reorders by Alt+Arrow without reassigning keys", async () => {
    const { edits } = backend([first, second]);
    render(<WorkspacesPage />);
    expect(await screen.findByRole("listbox")).toHaveAttribute("tabindex", "0");
    expect(list()).toHaveAccessibleDescription("Drag, or press ⌥ ↑ or ⌥ ↓, to reorder.");
    expect(within(list()).getAllByRole("option").every((option) => !option.hasAttribute("tabindex"))).toBe(true);
    fireEvent.keyDown(list(), { key: "ArrowDown" });
    fireEvent.keyDown(list(), { key: "Enter" });
    expect(button("Rename Mail")).toBeVisible();
    expect(screen.getByText("#123456")).toBeVisible();
    fireEvent.keyDown(list(), { key: "ArrowUp", altKey: true });
    expect(await screen.findByText("Mail moved to position 1 of 2.")).toBeInTheDocument();
    expect(edits).toHaveBeenCalledWith({ kind: "reorder", name: "Mail", position: 0 });
    expect(within(list()).getAllByRole("option")[1]).toHaveTextContent("⌥1");
  });

  it("explains why switching is unavailable while management is paused", async () => {
    backend([first], { status: { ...initial.status, ownership: "manager", enabled: true, paused: true } });
    render(<WorkspacesPage />);
    await openWorkspace("Code");
    const change = await screen.findByRole("button", { name: "Switch to" });
    expect(change).toBeDisabled();
    expect(change).toHaveAccessibleDescription("Resume window management to switch.");
    expect(screen.getByText("Resume window management to switch.")).toBeVisible();
  });

  it("lists fallback and live state with words and sets the display on this Mac", async () => {
    const { edits } = backend([first, second], { status: {
      ...initial.status, ownership: "manager",
      workspaces: [
        { name: "Mail", displayId: builtin.id, active: true, focused: false, members: 2, parked: 0, fallback: true },
      ],
    } });
    render(<WorkspacesPage />);
    expect(await screen.findByRole("option", { name: /Code.*Waiting.*Built-in/ })).toBeVisible();
    expect(screen.getByRole("option", { name: /Mail.*Active.*Built-in/ })).toBeVisible();
    await openWorkspace("Code");
    expect(screen.getByText("HISENSE is disconnected. This Workspace falls back to Built-in.")).toBeVisible();
    fireEvent.click(screen.getByRole("option", { name: /Mail/ }));
    expect(screen.getByLabelText("Preferred display")).toHaveValue("DELL");
    expect(screen.queryByLabelText("On this Mac")).toBeNull();
    expect(screen.getByText("Changes save as you go.")).toBeVisible();
    fireEvent.change(screen.getByLabelText("Preferred display"), { target: { value: "" } });
    expect(screen.getByText("Saving…")).toBeVisible();
    await waitFor(() => expect(screen.getByLabelText("Preferred display")).toHaveValue(""));
    expect(edits).toHaveBeenCalledWith({ kind: "display", name: "Mail", display: "" });
  });

  it("opens on Your desktop, starts each pane at its top and words each key", async () => {
    backend([first, second]);
    render(<WorkspacesPage />);
    expect(await screen.findAllByRole("heading", { name: "Your desktop", level: 2 })).toHaveLength(2);
    const pane = screen.getByRole("article");
    Object.defineProperty(pane, "scrollTop", { value: 640, writable: true });
    await openWorkspace("Code");
    expect(pane.scrollTop).toBe(0);
    expect(screen.getByText("Switches to Code")).toBeVisible();
    expect(screen.getByText("Shows on")).toBeVisible();
    pane.scrollTop = 640;
    fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
    expect(await screen.findAllByRole("heading", { name: "Your desktop", level: 2 })).toHaveLength(2);
    expect(pane.scrollTop).toBe(0);
    expect(within(list()).queryByRole("option", { selected: true })).toBeNull();
  });

  it("sets a Workspace's own layout and lists its number keys", async () => {
    const { edits } = backend([first, second], { tiling: { shortcuts: { direct: { "Alt+1": "workspace-switch Code", "Alt+Shift+1": "workspace-send-and-follow Code" } } } });
    render(<WorkspacesPage />);
    await openWorkspace("Code");
    const layout = screen.getByRole("radiogroup", { name: "Layout for Code" });
    expect(within(layout).getByRole("radio", { name: "Zones" })).toBeDisabled();
    expect(within(layout).getByRole("radio", { name: "Display default · Tiles" })).toBeChecked();
    fireEvent.click(within(layout).getByRole("radio", { name: "Accordion" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({ kind: "layout", name: "Code", layout: "accordion" }));
    expect(await screen.findByText("Code uses Accordion on every display.")).toBeVisible();
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Layout for Code" })).getByRole("radio", { name: /^Display default/ }));
    await waitFor(() => expect(edits).toHaveBeenLastCalledWith({ kind: "layout", name: "Code", layout: null }));
    const keys = screen.getByRole("combobox", { name: "Keys" });
    expect(keys).toHaveValue("1");
    expect(within(keys).getByRole("option", { name: "No number keys" })).toBeInTheDocument();
  });

  it("selects only the Behaviour row while its page is open", async () => {
    backend([first, second]);
    render(<WorkspacesPage />);
    expect(await screen.findAllByRole("heading", { name: "Your desktop", level: 2 })).toHaveLength(2);
    await openWorkspace("Code");
    expect(screen.getByRole("option", { name: /Code/, selected: true })).toBeInTheDocument();

    expect(screen.queryByRole("button", { name: /^Displays/ })).toBeNull();
    const spacing = screen.getAllByRole("button", { name: /^Layout and spacing/ })[0];
    fireEvent.click(spacing);

    expect(spacing).toHaveAttribute("aria-current", "page");
    expect(within(list()).queryByRole("option", { selected: true })).toBeNull();
  });

  it("selects the nearest Workspace after a reload removes the selection", async () => {
    const third = { ...second, name: "Web" };
    const { replaceWorkspaces } = backend([first, second, third]);
    render(<WorkspacesPage />);
    fireEvent.click(await screen.findByRole("option", { name: /Mail/ }));

    replaceWorkspaces([first, third]);
    fireEvent(window, new Event("focus"));
    expect(await screen.findByRole("option", { name: /Web/, selected: true })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Rename Web" })).toBeInTheDocument();

    replaceWorkspaces([first]);
    fireEvent(window, new Event("focus"));
    expect(await screen.findByRole("option", { name: /Code/, selected: true })).toBeInTheDocument();
  });

  it("guards duplicate names and previews rename links before any save", async () => {
    const { edits, calls } = backend([first, second]);
    render(<ToastProvider><WorkspacesPage /></ToastProvider>);
    await openWorkspace("Code");
    fireEvent.click(await screen.findByRole("button", { name: "Rename Code" }));
    const name = screen.getByRole("textbox", { name: "Name" });
    fireEvent.change(name, { target: { value: " mAIL " } });
    expect(screen.getByRole("alert")).toHaveTextContent("Mail already uses that name");
    expect(button("Continue")).toBeDisabled();
    fireEvent.change(name, { target: { value: "Review" } });
    fireEvent.click(button("Continue"));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText("Leader Cut Main › W › 1")).toBeVisible();
    expect(within(dialog).getByText("Morning")).toBeVisible();
    expect(edits).not.toHaveBeenCalled();
    fireEvent.keyDown(dialog, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    fireEvent.click(button("Rename Code"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Review" } });
    fireEvent.click(button("Continue"));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Rename" }));
    expect(await screen.findByRole("button", { name: "Rename Review" })).toBeVisible();
    expect(screen.getByText("Renamed Code to Review")).toBeVisible();
    expect(calls).toContainEqual({
      cmd: "live_workspace_request",
      payload: { request: { kind: "edit", folder: "/test/nimble", basedOn: "r1", edit: { kind: "rename", name: "Code", target: "Review" } } },
    });
  });

  it("undoes a removal with the Workspace's colour, display, place, layout and actions", async () => {
    const mail: NamedWorkspace = { ...second, layout: "accordion", enter: [{ command: "echo in" }], leave: [{ url: "https://example.com" }] };
    const { edits } = backend([first, mail]);
    render(<ToastProvider><WorkspacesPage /></ToastProvider>);
    await openWorkspace("Mail");
    fireEvent.click(await screen.findByLabelText("More actions for Mail"));
    fireEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    fireEvent.click(button("Remove Mail"));
    const notice = await screen.findByText(/^Removed Mail\./);
    fireEvent.click(within(notice).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({ kind: "addAction", name: "Mail", trigger: "leave", action: { url: "https://example.com" } }));
    expect(edits).toHaveBeenCalledWith({ kind: "create", name: "Mail", color: "#123456", display: "DELL", position: 1 });
    expect(edits).toHaveBeenCalledWith({ kind: "layout", name: "Mail", layout: "accordion" });
    expect(edits).toHaveBeenCalledWith({ kind: "addAction", name: "Mail", trigger: "enter", action: { command: "echo in" } });
    expect(screen.queryByText(/^Removed Mail\./)).toBeNull();
  });

  it("requires a destination, reports a stale removal, and returns to first run after the last removal", async () => {
    const { edits, reject } = backend([first, second]);
    render(<ToastProvider><WorkspacesPage /></ToastProvider>);
    const remove = async (name: string) => {
      await openWorkspace(name);
      fireEvent.click(await screen.findByLabelText(`More actions for ${name}`));
      fireEvent.click(screen.getByRole("menuitem", { name: "Remove…" }));
    };
    await remove("Code");
    expect(screen.getByRole("combobox", { name: "Move its windows and Bench targets to" })).toHaveValue("Mail");
    fireEvent.click(button("Remove Code"));
    expect(await screen.findByText(/^Removed Code\. Its windows moved to Mail/)).toBeVisible();
    expect(edits).toHaveBeenCalledWith({ kind: "remove", name: "Code", target: "Mail" });
    await remove("Mail");
    expect(screen.getByText("Windows stay on their displays.", { exact: false })).toBeVisible();
    reject("The configuration changed outside Nimble. Reload it before saving.");
    fireEvent.click(button("Remove Mail"));
    expect(await screen.findByRole("alert")).toHaveTextContent("changed outside");
    expect(button("Remove Mail")).toBeDisabled();
    expect(screen.queryByText(/^Removed Mail/)).not.toBeInTheDocument();
    fireEvent.click(button("Reload"));
    reject("");
    await remove("Mail");
    fireEvent.click(button("Remove Mail"));
    expect(await screen.findByText("No Workspaces yet")).toBeVisible();
    expect(edits).toHaveBeenLastCalledWith({ kind: "remove", name: "Mail", target: null });
  });

  it("folds the left panel into a remembered rail and puts focus on the replacement control", async () => {
    backend([first]);
    render(<WorkspacesPage />);
    await screen.findByRole("listbox");
    const separator = screen.getByRole("separator", { name: "Resize Workspaces" });
    fireEvent.keyDown(separator, { key: "ArrowRight" });
    expect(localStorage.getItem("nimble.workspaces.listWidth")).toBe("316");
    fireEvent.click(button("Hide Workspaces"));
    expect(button("Show Workspaces")).toHaveFocus();
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(localStorage.getItem("nimble.workspaces.listFolded")).toBe("true");
    fireEvent.click(button("Show Workspaces"));
    expect(button("Hide Workspaces")).toHaveFocus();
  });

  it("keeps the map beside a rail at a narrow width and returns to the rail on Escape", async () => {
    const width = vi.spyOn(window, "innerWidth", "get").mockReturnValue(750);
    try {
      backend([first]);
      render(<WorkspacesPage />);
      const rail = within(await screen.findByRole("navigation", { name: "Workspaces and Behaviour" }));
      expect(screen.queryByRole("listbox")).toBeNull();
      expect(screen.queryByRole("separator", { name: "Resize pane" })).toBeNull();
      expect(screen.getByRole("separator", { name: "Resize action panel" })).toBeVisible();
      expect(screen.getAllByRole("heading", { name: "Your desktop" })[0]).toBeVisible();
      fireEvent.click(rail.getByRole("button", { name: "Code" }));
      expect(button("Back to the map")).toHaveFocus();
      expect(screen.getByRole("button", { name: "Rename Code" })).toBeVisible();
      fireEvent.keyDown(button("Back to the map"), { key: "Escape" });
      await waitFor(() => expect(rail.getByRole("button", { name: "Code" })).toHaveFocus());
      fireEvent.click(rail.getByRole("button", { name: /^Keys/ }));
      expect(await screen.findByRole("heading", { name: "Keys" })).toBeVisible();
    } finally {
      width.mockRestore();
    }
  });


  it("shows a recovered configuration without letting edits overwrite it", async () => {
    backend([first], { upgraded: true, problem: "tiling.toml has a mistake" });
    render(<WorkspacesPage />);
    expect(await screen.findByRole("alert")).toHaveTextContent("tiling.toml has a mistake");
    await openWorkspace("Code");
    expect(button("New")).toBeDisabled();
    expect(button("Rename Code")).toBeDisabled();
    expect(screen.getByText("Saving unavailable.")).toBeVisible();
    expect(screen.getByText(/previous built-in Workspaces/)).toBeVisible();
  });

  it("remembers that the upgrade notice was dismissed", async () => {
    backend([first], { upgraded: true });
    const { unmount } = render(<WorkspacesPage />);
    const notice = await screen.findByText(/previous built-in Workspaces were saved/);
    expect(notice.closest(".notice")).toHaveClass("info");
    fireEvent.click(button("Dismiss"));
    expect(screen.queryByText(/previous built-in Workspaces/)).toBeNull();
    expect(localStorage.getItem("nimble.workspaces.upgradeNoticeDismissed")).toBe("true");
    unmount();
    render(<WorkspacesPage />);
    await screen.findByRole("listbox");
    expect(screen.queryByText(/previous built-in Workspaces/)).toBeNull();
  });

  it("explains an unsaved upgrade until it can be saved, and an undone edit until dismissed", async () => {
    backend([first], {
      upgraded: true, upgradeError: "tiling.toml has a mistake on line 3.",
      notice: "Nimble undid a Workspace edit that could not finish.",
    });
    render(<WorkspacesPage />);
    const alerts = await screen.findAllByRole("alert");
    expect(alerts.map((alert) => alert.textContent).join(" ")).toMatch(/couldn’t save them to tiling.toml yet\. tiling.toml has a mistake on line 3\./);
    expect(button("Try again")).toBeVisible();
    expect(button("New")).toBeEnabled();
    fireEvent.click(button("Dismiss"));
    expect(screen.queryByText(/undid a Workspace edit/)).toBeNull();
    expect(screen.getByText(/couldn’t save them/)).toBeVisible();
  });

  it("adds, reorders, removes and reports results on enter and leave actions", async () => {
    const mail: NamedWorkspace = {
      ...second,
      enter: [
        { bench: "Inbox zero" },
        { command: 'shortcuts run "Focus: Mail"' },
        { app: "com.spotify.client", label: "Spotify" },
      ],
      leave: [{ command: 'shortcuts run "Focus: Off"' }],
    };
    const { edits } = backend([mail], {
      status: {
        ...initial.status,
        ownership: "manager",
        enabled: true,
        actionResults: {
          Mail: {
            enter: [
              { ok: true, message: "Switched", atMs: 1000 },
              null,
              { ok: false, message: "Spotify isn’t installed.", atMs: 1001 },
            ],
            leave: [{ ok: true, message: "Ran · exit 0", atMs: 1002 }],
          },
        },
      },
    });
    render(<WorkspacesPage />);
    await openWorkspace("Mail");
    const enterSec = await screen.findByRole("region", { name: "When you switch to Mail" });
    const leaveSec = screen.getByRole("region", { name: "When you leave Mail" });

    expect(within(enterSec).getByText("Switch to Bench Inbox zero")).toBeVisible();
    expect(within(enterSec).getByText("Switched")).toBeVisible();
    expect(within(enterSec).getByText('shortcuts run "Focus: Mail"')).toBeVisible();
    expect(within(enterSec).getByText(/Failed · Spotify isn’t installed\./)).toBeVisible();
    expect(within(leaveSec).getByText("Ran · exit 0")).toBeVisible();
    expect(screen.queryByText("4 Workspace actions")).not.toBeInTheDocument();

    expect(within(enterSec).getByRole("list")).toHaveAccessibleDescription("Drag, or press ⌥ ↑ or ⌥ ↓, to reorder.");
    expect(within(enterSec).getAllByTitle("Drag, or press ⌥ ↑ or ⌥ ↓, to reorder.")).toHaveLength(3);

    const secondItem = within(enterSec).getByLabelText(/Run a command, action 2 of 3/);
    fireEvent.keyDown(secondItem, { key: "ArrowUp", altKey: true });
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "reorderAction", name: "Mail", trigger: "enter", from: 1, to: 0,
    }));

    const items = within(enterSec).getAllByRole("listitem");
    const dataTransfer = { effectAllowed: "", setData: vi.fn() };
    fireEvent.dragStart(items[0], { dataTransfer });
    fireEvent.dragOver(items[2], { dataTransfer });
    fireEvent.drop(items[2], { dataTransfer });
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "reorderAction", name: "Mail", trigger: "enter", from: 0, to: 2,
    }));

    fireEvent.click(within(enterSec).getByRole("button", { name: "Remove Open Spotify" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "removeAction", name: "Mail", trigger: "enter", index: 1,
    }));

    fireEvent.click(within(enterSec).getByRole("button", { name: "Add action" }));
    fireEvent.click(within(enterSec).getByRole("menuitem", { name: "Open a URL" }));
    const urlInput = within(enterSec).getByRole("textbox", { name: "URL" });
    fireEvent.change(urlInput, { target: { value: "not-a-url" } });
    fireEvent.click(within(enterSec).getByRole("button", { name: "Add" }));
    expect(within(enterSec).getByRole("alert")).toHaveTextContent("Enter an http://, https:// or mailto: URL.");
    fireEvent.change(urlInput, { target: { value: "file:///Users/me/notes.txt" } });
    fireEvent.click(within(enterSec).getByRole("button", { name: "Add" }));
    expect(within(enterSec).getByRole("alert")).toHaveTextContent("Enter an http://, https:// or mailto: URL.");
    fireEvent.change(urlInput, { target: { value: "https://mail.example.com" } });
    fireEvent.click(within(enterSec).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "addAction", name: "Mail", trigger: "enter", action: { url: "https://mail.example.com" },
    }));

    fireEvent.click(within(leaveSec).getByRole("button", { name: "Add action" }));
    fireEvent.click(within(leaveSec).getByRole("menuitem", { name: "Switch to a Bench" }));
    fireEvent.change(within(leaveSec).getByRole("combobox", { name: "Bench" }), { target: { value: "Morning" } });
    fireEvent.click(within(leaveSec).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "addAction", name: "Mail", trigger: "leave", action: { bench: "Morning" },
    }));

    fireEvent.click(within(enterSec).getByRole("button", { name: "Add action" }));
    fireEvent.click(within(enterSec).getByRole("menuitem", { name: "Open an app" }));
    fireEvent.click(await within(enterSec).findByRole("button", { name: /Spotify/ }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "addAction", name: "Mail", trigger: "enter", action: { app: "com.spotify.client", label: "Spotify" },
    }));

    fireEvent.click(within(leaveSec).getByRole("button", { name: "Add action" }));
    fireEvent.click(within(leaveSec).getByRole("menuitem", { name: "Run a command" }));
    fireEvent.click(within(leaveSec).getByRole("button", { name: "Add" }));
    expect(within(leaveSec).getByRole("alert")).toHaveTextContent("Enter a command to run.");
    fireEvent.change(within(leaveSec).getByRole("textbox", { name: "Command" }), { target: { value: "echo bye" } });
    fireEvent.click(within(leaveSec).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(edits).toHaveBeenCalledWith({
      kind: "addAction", name: "Mail", trigger: "leave", action: { command: "echo bye" },
    }));
  });

  it("explains why a Bench action is unavailable when there are no Benches", async () => {
    backend([first], { benches: [] });
    render(<WorkspacesPage />);
    await openWorkspace("Code");
    const enter = within(await screen.findByRole("region", { name: "When you switch to Code" }));
    fireEvent.click(enter.getByRole("button", { name: "Add action" }));
    expect(enter.getByRole("menuitem", { name: /Switch to a Bench.*Make a Bench first/ })).toBeDisabled();
    expect(enter.getByRole("menuitem", { name: "Run a command" })).toBeEnabled();
  });

  it.each(["windows", "linux"] as const)("edits Workspace actions on %s for a Mac", async (platform) => {
    const mail: NamedWorkspace = { ...second, enter: [{ command: "echo hi" }] };
    const { edits } = backend([mail]);
    render(
      <HostContext.Provider value={{ platform, wayland: false }}>
        <WorkspacesPage />
      </HostContext.Provider>,
    );
    await openWorkspace("Mail");
    const enter = within(await screen.findByRole("region", { name: "When you switch to Mail" }));
    expect(screen.getByText("Workspace actions run on macOS.")).toBeVisible();
    fireEvent.click(enter.getByRole("button", { name: "Remove Run a command" }));
    await waitFor(() => expect(enter.queryByText("echo hi")).toBeNull());

    fireEvent.click(enter.getByRole("button", { name: "Add action" }));
    fireEvent.click(enter.getByRole("menuitem", { name: "Open an app" }));
    fireEvent.change(enter.getByRole("textbox", { name: "The app’s name or bundle ID on your Mac" }), {
      target: { value: "com.apple.Safari" },
    });
    fireEvent.click(enter.getByRole("button", { name: "Add" }));
    expect(await enter.findByText("Open com.apple.Safari")).toBeVisible();
    expect(edits).toHaveBeenLastCalledWith({
      kind: "addAction", name: "Mail", trigger: "enter", action: { app: "com.apple.Safari" },
    });
  });
});
