import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { HostContext, type Host } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import { unavailableTargets } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type { Profile } from "../workspace/api";
import { WorkspacesContext, type Workspaces } from "../workspace/useWorkspaces";
import LeaderPage, { type LeaderFocus } from "./LeaderPage";
import type { Leader, LeaderConfig, LeaderStatus, MenuItem } from "./types";
import { LeadersContext, type Leaders } from "./useLeaders";

const slack: MenuItem = {
  type: "action",
  key: "a",
  action: { id: "slack", label: "Slack", targets: { ...unavailableTargets(), linux: { type: "url", url: "https://slack.com" } } },
};
const term: MenuItem = {
  type: "action",
  key: "t",
  action: { id: "term", label: "Terminal", targets: { ...unavailableTargets(), linux: { type: "app", app: { kind: "desktopId", id: "term.desktop" } } } },
};
const empty: MenuItem = { type: "submenu", key: "e", label: "Empty", items: [] };
const tools: MenuItem = { type: "submenu", key: "m", label: "Tools", items: [term, empty] };
const desk: MenuItem = { type: "workspace", key: "d", label: "Launch Desk", profileId: "desk", mode: "activate" };

const main: Leader = {
  id: "main",
  name: "Main",
  trigger: { key: "Control+Alt+Space", mode: "shortcut", holdMs: 300 },
  helpMode: "delayed",
  helpDelayMs: 2000,
  items: [slack, tools, desk],
};
const code: Leader = { ...main, id: "code", name: "Code", trigger: { key: "", mode: "shortcut", holdMs: 300 }, items: [] };

const status: LeaderStatus = { error: null, suggestions: [], nativeInput: true, portal: { state: "notUsed" } };
const deskProfile: Profile = { id: "desk", name: "Desk", items: [] };

interface Options {
  config?: LeaderConfig | null;
  focus?: LeaderFocus | null;
  profiles?: Profile[];
  host?: Host;
}

/** Leader Cuts with a draft held in state, as the real store holds it. */
function show({ config = { leaders: [main, code] }, focus = null, profiles = [deskProfile], host = { platform: "linux", wayland: false } }: Options = {}) {
  const calls = mockCommands({
    leader_request: () => null,
    runtime_request: ({ request }) => {
      if (request.kind === "permissions") return { accessibility: "allowed", inputMonitoring: "allowed" };
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  const edits = vi.fn<(next: LeaderConfig) => void>();
  const workspaces: Workspaces = { snapshot: null, profiles, error: null, save: { state: "saved" }, change: () => {}, reload: async () => null };

  function Harness() {
    const [draft, setDraft] = useState(config);
    const leaders: Leaders = {
      config: draft,
      saved: config,
      status,
      dirty: !!draft && draft !== config,
      saving: false,
      changedOutside: false,
      error: null,
      recoveredFrom: null,
      edit: (next) => {
        setDraft(next);
        edits(next);
      },
      save: async () => true,
      discard: () => setDraft(config),
      reload: () => {},
    };
    return (
      <HostContext.Provider value={host}>
        <WorkspacesContext.Provider value={workspaces}>
          <LeadersContext.Provider value={leaders}>
            <ToastProvider>
              <LeaderPage focus={focus} />
            </ToastProvider>
          </LeadersContext.Provider>
        </WorkspacesContext.Provider>
      </HostContext.Provider>
    );
  }

  render(<Harness />);
  /** The leaders as last edited. */
  const latest = () => edits.mock.lastCall?.[0].leaders ?? [];
  return { calls, edits, latest };
}

const map = () => screen.getByRole("group", { name: "Keys in this menu" });
const tree = () => screen.getByRole("region", { name: "Menu tree" });
const inspector = () => screen.getByRole("complementary", { name: "Inspector" });
const crumbs = () => screen.getByRole("navigation", { name: "Menu path" });
const here = () => within(crumbs()).getByRole("button", { current: "location" });

describe("LeaderPage", () => {
  it("waits for the leaders to load", () => {
    show({ config: null });
    expect(screen.getByText("Loading Leader Cuts…")).toBeInTheDocument();
  });

  it("starts with no leaders, adds one and fills it from an idea", async () => {
    const { latest } = show({ config: { leaders: [] }, profiles: [] });
    expect(screen.getByText("No leaders yet")).toBeInTheDocument();
    expect(screen.getByText(/such as Ctrl\+Alt\+Space, that opens a menu/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
    expect(await screen.findByText("Added Leader 1. Name it, record its key, then save.")).toBeInTheDocument();
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Leader 1");
    expect(screen.getByRole("heading", { name: "What should Leader 1 do?" })).toBeInTheDocument();

    const workspaces = screen.getByRole("button", { name: /^Workspaces/ });
    expect(workspaces).toBeDisabled();
    expect(workspaces).toHaveTextContent("Make a workspace first, then give each one a key here.");

    fireEvent.click(screen.getByRole("button", { name: /^Links/ }));
    expect(await screen.findByText("Links filled with 3 keys. Change any of them, then save.")).toBeInTheDocument();
    expect(latest()[0]).toMatchObject({ name: "Links", items: [{ key: "g" }, { key: "c" }, { key: "m" }] });
    expect(within(inspector()).getByRole("button", { name: "Key g. Click, then press a new key." })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: /What should/ })).not.toBeInTheDocument();
  });

  it("offers Right ⌘ as the example leader on macOS", () => {
    show({ config: { leaders: [] }, host: { platform: "macos", wayland: false } });
    expect(screen.getByText(/such as Right ⌘, that opens a menu/)).toBeInTheDocument();
  });

  it("lists the leaders, selects one and fills a named leader without renaming it", async () => {
    const { latest } = show();
    const list = screen.getByRole("list", { name: "Leaders" });
    const mainRow = within(list).getByRole("button", { name: /Main/ });
    expect(mainRow).toHaveAttribute("aria-current", "true");
    expect(mainRow).toHaveTextContent("Shortcut · 5 items");
    const codeRow = within(list).getByRole("button", { name: /Code/ });
    expect(codeRow).toHaveTextContent("No key yet · empty");
    expect(codeRow).toHaveTextContent("—");

    fireEvent.click(codeRow);
    expect(codeRow).toHaveAttribute("aria-current", "true");
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Code");
    expect(screen.getByText("Code menu")).toBeInTheDocument();

    // A named leader keeps its name.
    fireEvent.click(screen.getByRole("button", { name: /^Projects/ }));
    expect(await screen.findByText("Code filled with 1 key. Change any of them, then save.")).toBeInTheDocument();
    expect(latest()[1]).toMatchObject({ name: "Code", items: [{ type: "submenu", key: "p", label: "My project" }] });
    // The first item is selected.
    expect(within(inspector()).getByRole("button", { name: /^Key p/ })).toBeInTheDocument();

    // The other leader's key on the map switches back.
    fireEvent.click(within(map()).getByRole("button", { name: /^Main leader/ }));
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Main");
  });

  it("fills a workspaces idea from the saved workspaces", async () => {
    const { latest } = show({ config: { leaders: [{ ...main, name: "Leader 2", items: [] }] } });
    fireEvent.click(screen.getByRole("button", { name: /^Workspaces/ }));
    expect(await screen.findByText("Workspaces filled with 1 key. Change any of them, then save.")).toBeInTheDocument();
    expect(latest()[0]).toMatchObject({ name: "Workspaces", items: [{ type: "workspace", key: "d", profileId: "desk" }] });
  });

  it("flags two leaders on one key", () => {
    show({ config: { leaders: [main, { ...code, trigger: main.trigger }] } });
    expect(screen.getAllByLabelText("Another leader uses the same key")).toHaveLength(2);
  });

  it("adds an item on a free key of the keyboard map", () => {
    const { latest } = show();
    fireEvent.click(within(map()).getByRole("button", { name: "Q, free" }));
    const add = screen.getByRole("menu", { name: "Add on q" });
    fireEvent.click(within(add).getByRole("menuitem", { name: "Open website" }));
    expect(screen.queryByRole("menu", { name: "Add on q" })).not.toBeInTheDocument();
    expect(latest()[0].items).toHaveLength(4);
    expect(latest()[0].items[3]).toMatchObject({ type: "action", key: "q", action: { label: "Open website", targets: { linux: { type: "url", url: "" } } } });
    expect(within(map()).getByRole("button", { name: "Q, Website, Open website" })).toHaveAttribute("aria-pressed", "true");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Open website");
  });

  it("selects a typed key, opens a menu and goes back up with ⌫ and the breadcrumbs", () => {
    show();
    fireEvent.click(within(map()).getByRole("button", { name: "A, Website, Slack" }));
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Slack");
    expect(within(tree()).getByRole("button", { name: "Slack" })).toHaveAttribute("aria-current", "true");

    fireEvent.doubleClick(within(map()).getByRole("button", { name: "M, Menu, Tools" }));
    expect(here()).toHaveTextContent("Tools");
    expect(within(map()).getByRole("button", { name: "T, App, Terminal" })).toBeInTheDocument();
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Tools");
    expect(screen.getByRole("button", { name: "Add to Tools" })).toBeInTheDocument();

    // ⌫ while typing in a field stays put.
    fireEvent.keyDown(within(inspector()).getByLabelText("Label"), { key: "Backspace" });
    expect(here()).toHaveTextContent("Tools");

    fireEvent.keyDown(document.body, { key: "Backspace" });
    expect(here()).toHaveTextContent("Main");
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Main");
    // At the top ⌫ does nothing.
    fireEvent.keyDown(document.body, { key: "Backspace" });
    expect(here()).toHaveTextContent("Main");

    fireEvent.click(within(tree()).getByRole("button", { name: "Terminal" }));
    expect(here()).toHaveTextContent("Tools");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Terminal");
    expect(screen.getByRole("button", { name: "Add to Tools" })).toBeInTheDocument();
    fireEvent.click(within(crumbs()).getByRole("button", { name: "Main" }));
    expect(here()).toHaveTextContent("Main");
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Main");
  });

  it("opens a menu from the item inspector", () => {
    show();
    fireEvent.click(within(tree()).getByRole("button", { name: "Tools" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Open menu" }));
    expect(here()).toHaveTextContent("Tools");
    // The menu stays selected as you enter it.
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Tools");
  });

  it("opens on a focused item, says when a menu is empty and goes up with ⌫", () => {
    show({ focus: { leaderId: "main", keys: ["m", "e", "x"] } });
    expect(here()).toHaveTextContent("Empty");
    expect(within(inspector()).getByText("Pick a key")).toBeInTheDocument();
    expect(within(inspector()).getByText("This menu is empty.")).toBeInTheDocument();
    fireEvent.keyDown(document.body, { key: "Backspace" });
    expect(here()).toHaveTextContent("Tools");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Empty");
  });

  it("opens on a leader's item from a focus", () => {
    show({ focus: { leaderId: "main", keys: ["m", "t"] } });
    expect(here()).toHaveTextContent("Tools");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Terminal");
    fireEvent.keyDown(document.body, { key: "Backspace" });
    expect(here()).toHaveTextContent("Main");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Tools");
  });

  it("selects, collapses and reorders the tree", () => {
    const { latest } = show();
    fireEvent.click(within(tree()).getByRole("button", { name: "Slack" }));
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Slack");

    fireEvent.click(within(tree()).getByRole("button", { name: "Collapse Tools" }));
    expect(within(tree()).queryByRole("button", { name: "Terminal" })).not.toBeInTheDocument();
    fireEvent.click(within(tree()).getByRole("button", { name: "Expand Tools" }));
    expect(within(tree()).getByRole("button", { name: "Terminal" })).toBeInTheDocument();

    // Collapsed menus open again when the map goes into them.
    fireEvent.click(within(tree()).getByRole("button", { name: "Collapse Tools" }));
    fireEvent.doubleClick(within(map()).getByRole("button", { name: "M, Menu, Tools" }));
    expect(within(tree()).getByRole("button", { name: "Terminal" })).toBeInTheDocument();
    fireEvent.click(within(crumbs()).getByRole("button", { name: "Main" }));

    const grip = within(tree()).getByRole("button", { name: "Move Slack. Use the arrow keys." });
    fireEvent.keyDown(grip, { key: "ArrowUp" });
    expect(latest()).toEqual([]);
    fireEvent.click(within(tree()).getByRole("button", { name: "Slack" }));
    fireEvent.keyDown(grip, { key: "ArrowDown" });
    expect(latest()[0].items.map((item) => item.key)).toEqual(["m", "a", "d"]);
    // The moved item stays selected.
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Slack");

    fireEvent.keyDown(within(tree()).getByRole("button", { name: "Move Launch Desk. Use the arrow keys." }), { key: "ArrowUp" });
    expect(latest()[0].items.map((item) => item.key)).toEqual(["m", "d", "a"]);
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Slack");

    fireEvent.click(within(tree()).getByRole("button", { name: "How it opens" }));
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Main");
  });

  it("adds items from the Add menu at the top and inside a menu", () => {
    const { latest } = show();
    const add = () => screen.getByRole("button", { name: /^Add( to .*)?$/ });
    fireEvent.click(add());
    expect(add()).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(screen.getByRole("menuitem", { name: /^Action/ }), { key: "Escape" });
    expect(screen.queryByRole("menuitem", { name: /^Action/ })).not.toBeInTheDocument();

    fireEvent.click(add());
    fireEvent.mouseDown(screen.getByRole("menuitem", { name: /^Menu/ }));
    expect(screen.getByRole("menuitem", { name: /^Menu/ })).toBeInTheDocument();
    fireEvent.mouseDown(document.body);
    expect(screen.queryByRole("menuitem", { name: /^Menu/ })).not.toBeInTheDocument();

    fireEvent.click(add());
    fireEvent.click(screen.getByRole("menuitem", { name: /^Menu/ }));
    expect(latest()[0].items[3]).toEqual({ type: "submenu", key: "b", label: "New menu", items: [] });
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("New menu");

    fireEvent.click(screen.getByRole("button", { name: "Add to New menu" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /^Workspace/ }));
    expect(latest()[0].items[3]).toMatchObject({ key: "b", items: [{ type: "workspace", key: "a", profileId: "", mode: "activate" }] });
    expect(here()).toHaveTextContent("New menu");
    expect(within(inspector()).getByLabelText("Workspace")).toHaveValue("");
  });

  it("says when a menu has no free key", async () => {
    const keys = [..."abcdefghijklmnopqrstuvwxyz0123456789"];
    const full: Leader = { ...main, items: keys.map((key) => ({ ...desk, key })) };
    const { edits } = show({ config: { leaders: [full] } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /^Action/ }));
    expect(await screen.findByText("This menu has no free key. Change a key or add a menu.")).toBeInTheDocument();
    expect(edits).not.toHaveBeenCalled();
  });

  it("changes an item's key and deletes items", async () => {
    const { latest } = show();
    fireEvent.click(within(tree()).getByRole("button", { name: "Slack" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: /^Key a/ }));
    fireEvent.keyDown(within(inspector()).getByRole("button", { name: /^Listening/ }), { key: "z" });
    expect(latest()[0].items[0]).toMatchObject({ key: "z", action: { label: "Slack" } });
    expect(within(inspector()).getByRole("button", { name: /^Key z/ })).toBeInTheDocument();

    fireEvent.change(within(inspector()).getByLabelText("Label"), { target: { value: "Chat" } });
    expect(latest()[0].items[0]).toMatchObject({ key: "z", action: { label: "Chat" } });

    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    expect(await screen.findByText("Deleted Chat. Save to keep it deleted.")).toBeInTheDocument();
    expect(latest()[0].items.map((item) => item.key)).toEqual(["m", "d"]);
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Main");

    // Deleting inside a menu selects the menu.
    fireEvent.click(within(tree()).getByRole("button", { name: "Terminal" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    expect(latest()[0].items[0]).toMatchObject({ key: "m", items: [{ key: "e" }] });
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Tools");
  });

  it("renames a leader, lets you try it only while saved, and removes it", async () => {
    const { calls, latest } = show();
    fireEvent.click(within(inspector()).getByRole("button", { name: "Try it" }));
    await waitFor(() => expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "open", leaderId: "main" } } }));

    fireEvent.change(within(inspector()).getByLabelText("Leader name"), { target: { value: "Apps" } });
    expect(latest()[0].name).toBe("Apps");
    expect(within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: /Apps/ })).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Try it" })).toBeDisabled();

    fireEvent.click(within(inspector()).getByRole("button", { name: "Remove leader" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("Removed Apps. Save to keep it removed.")).toBeInTheDocument();
    expect(latest().map((leader) => leader.id)).toEqual(["code"]);
    expect(within(inspector()).getByLabelText("Leader name")).toHaveValue("Code");
  });
});
