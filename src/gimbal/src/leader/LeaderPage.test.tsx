import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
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
  leaderStatus?: LeaderStatus;
  /** The configuration a reload from disk brings in, as after an outside edit. */
  outside?: LeaderConfig;
}

/** Leader Cuts with a draft held in state, as the real store holds it. */
function show({ config = { leaders: [main, code] }, focus = null, profiles = [deskProfile], host = { platform: "linux", wayland: false }, leaderStatus = status, outside }: Options = {}) {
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
    const [base, setBase] = useState(config);
    const [draft, setDraft] = useState(config);
    const leaders: Leaders = {
      config: draft,
      saved: base,
      status: leaderStatus,
      dirty: !!draft && draft !== base,
      saving: false,
      changedOutside: false,
      error: null,
      recoveredFrom: null,
      edit: (next) => {
        setDraft(next);
        edits(next);
      },
      save: async () => true,
      discard: () => setDraft(base),
      reload: () => {},
    };
    return (
      <HostContext.Provider value={host}>
        <WorkspacesContext.Provider value={workspaces}>
          <LeadersContext.Provider value={leaders}>
            <ToastProvider>
              <LeaderPage focus={focus} />
              {outside && (
                <button type="button" onClick={() => {
                  setBase(outside);
                  setDraft(outside);
                }}>
                  Reload from disk
                </button>
              )}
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

describe("Hyper shortcuts", () => {
  const host: Host = { platform: "macos", wayland: false };
  const hyperStatus: LeaderStatus = { ...status, hyper: { supported: true, enabled: true, active: true, error: null } };
  const hyper: Leader = { ...code, id: "hyper", name: "Hyper shortcuts", trigger: { key: "Hyper", mode: "hyper", holdMs: 300 } };

  it("creates a Hyper group from the sidebar and assigns a key without recording a chord", () => {
    const { latest } = show({ host, leaderStatus: hyperStatus });
    fireEvent.click(screen.getByRole("button", { name: "Hyper shortcuts, no shortcuts yet. Click to assign keys." }));
    expect(within(inspector()).getByRole("heading", { name: "Hyper shortcuts" })).toBeInTheDocument();
    fireEvent.click(within(map()).getByRole("button", { name: "Hyper + Q, free" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Open website" }));
    fireEvent.change(within(inspector()).getByLabelText("Label"), { target: { value: "Search" } });
    expect(latest()).toHaveLength(3);
    expect(latest()[2]).toMatchObject({ name: "Hyper shortcuts", trigger: { mode: "hyper" }, items: [{ key: "q", action: { label: "Search" } }] });
    expect(within(map()).getByRole("button", { name: "Hyper + Q, Website, Search" })).toBeInTheDocument();
  });

  it("uses ordinary key labels for Hyper shortcuts on the map and in the tree", () => {
    show({ host, leaderStatus: hyperStatus, config: { leaders: [{ ...hyper, items: [slack] }] } });
    expect(within(map()).getByRole("button", { name: "Hyper + Q, free" })).toHaveTextContent(/^Q$/);
    expect(within(map()).getByRole("button", { name: "Hyper + F12, free" })).toHaveTextContent(/^F12$/);
    expect(within(map()).getByRole("button", { name: /^Hyper \+ A,/ })).toHaveTextContent(/^ASlack$/);
    expect(within(tree()).getByText("a", { selector: "kbd" })).toHaveTextContent(/^a$/);
  });

  it("shares the selected keyboard between leaders and Hyper, including explicit changes and reopening", () => {
    const config = { leaders: [main, hyper] };
    localStorage.setItem("gimbal.leaderCuts.keyboard", "macbook");
    show({ host, leaderStatus: hyperStatus, config });
    expect(screen.getByRole("button", { name: "Keyboard: MacBook keyboard" })).toBeInTheDocument();

    fireEvent.click(rowOf("Hyper shortcuts"));
    expect(screen.getByRole("button", { name: "Keyboard: MacBook keyboard" })).toBeInTheDocument();
    expect(within(map()).queryByRole("button", { name: /^Hyper \+ Num 5,/ })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Keyboard: MacBook keyboard" }));
    fireEvent.click(screen.getByRole("menuitemradio", { name: /^Magic Keyboard.*Function row/ }));
    expect(screen.getByRole("button", { name: "Keyboard: Magic Keyboard" })).toBeInTheDocument();
    fireEvent.click(rowOf("Main"));
    expect(screen.getByRole("button", { name: "Keyboard: Magic Keyboard" })).toBeInTheDocument();
    fireEvent.click(rowOf("Hyper shortcuts"));
    expect(screen.getByRole("button", { name: "Keyboard: Magic Keyboard" })).toBeInTheDocument();

    cleanup();
    show({ host, leaderStatus: hyperStatus, config, focus: { leaderId: "hyper" } });
    expect(screen.getByRole("button", { name: "Keyboard: Magic Keyboard" })).toBeInTheDocument();
  });

  it("opens existing Hyper assignments from the physical Hyper key and keeps ordinary menu keys inside a submenu", () => {
    const { edits } = show({ host, leaderStatus: hyperStatus, config: { leaders: [main, { ...hyper, items: [tools] }] } });
    fireEvent.click(within(map()).getByRole("button", { name: /Caps Lock.*Hyper/ }));
    fireEvent.doubleClick(within(map()).getByRole("button", { name: "Hyper + M, Menu, Tools" }));
    expect(within(map()).getByRole("button", { name: "T, App, Terminal" })).toBeInTheDocument();
    expect(edits).not.toHaveBeenCalled();
  });

  it("keeps assignments in the sidebar and preserves them when closing Hyper settings", () => {
    const { edits } = show({ host, leaderStatus: hyperStatus, config: { leaders: [main, hyper] } });
    fireEvent.click(screen.getByRole("button", { name: "Configure Hyper key" }));
    expect(screen.queryByRole("button", { name: "Assign shortcuts" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expectLeader("Main");
    fireEvent.click(rowOf("Hyper shortcuts"));
    expect(within(inspector()).getByRole("heading", { name: "Hyper shortcuts" })).toBeInTheDocument();
    expect(edits).not.toHaveBeenCalled();
  });

  it("keeps assignments when Hyper is off or unsupported", () => {
    show({ config: { leaders: [hyper] } });
    expect(within(inspector()).getByText("Hyper is not active on this computer. Your shortcuts are kept.")).toBeInTheDocument();
    expect(within(inspector()).queryByRole("button", { name: "Configure Hyper key" })).not.toBeInTheDocument();
  });
});

const map = () => screen.getByRole("group", { name: "Keys in this menu" });
const tree = () => screen.getByRole("region", { name: "Menu tree" });
const inspector = () => screen.getByRole("complementary", { name: "Inspector" });
const crumbs = () => screen.getByRole("navigation", { name: "Menu path" });
const here = () => within(crumbs()).getByRole("button", { current: "location" });
const dialog = () => screen.getByRole("dialog");
/** A leader's row, apart from its Edit control. */
const rowOf = (name: string) => within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: new RegExp(`^(?!Edit ).*${name}`) });
/** The inspector shows this leader's summary. */
const expectLeader = (name: string) => {
  expect(within(inspector()).getByRole("button", { name: "Edit leader" })).toBeInTheDocument();
  expect(within(inspector()).getByText(name, { selector: ".trig-note b" })).toBeInTheDocument();
};

beforeEach(() => {
  localStorage.removeItem("gimbal.leaderCuts.autosave");
  localStorage.removeItem("gimbal.leaderCuts.keyboard");
});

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
    expect(within(dialog()).getByLabelText("Leader name")).toHaveValue("Leader 1");
    expect(within(dialog()).getByLabelText("Leader name")).toHaveFocus();
    fireEvent.click(within(dialog()).getByRole("button", { name: "Add leader" }));
    expect(await screen.findByText("Added Leader 1.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expectLeader("Leader 1");
    expect(screen.getByRole("heading", { name: "What should Leader 1 do?" })).toBeInTheDocument();

    const workspaces = screen.getByRole("button", { name: /^Workspaces/ });
    expect(workspaces).toBeDisabled();
    expect(workspaces).toHaveTextContent("Make a workspace first, then give each one a key here.");

    fireEvent.click(screen.getByRole("button", { name: /^Links/ }));
    expect(await screen.findByText("Links filled with 3 keys. Change any of them.")).toBeInTheDocument();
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
    const mainRow = rowOf("Main");
    expect(mainRow).toHaveAttribute("aria-current", "true");
    expect(mainRow).toHaveTextContent("Shortcut · 5 items");
    const codeRow = rowOf("Code");
    expect(codeRow).toHaveTextContent("No key yet · empty");
    expect(codeRow).toHaveTextContent("—");

    fireEvent.click(codeRow);
    expect(codeRow).toHaveAttribute("aria-current", "true");
    expectLeader("Code");
    expect(screen.getByText("Code menu")).toBeInTheDocument();

    // A named leader keeps its name.
    fireEvent.click(screen.getByRole("button", { name: /^Projects/ }));
    expect(await screen.findByText("Code filled with 1 key. Change any of them.")).toBeInTheDocument();
    expect(latest()[1]).toMatchObject({ name: "Code", items: [{ type: "submenu", key: "p", label: "My project" }] });
    // The first item is selected.
    expect(within(inspector()).getByRole("button", { name: /^Key p/ })).toBeInTheDocument();

    // The other leader's key on the map switches back.
    fireEvent.click(within(map()).getByRole("button", { name: /^Main leader/ }));
    expectLeader("Main");
  });

  it("fills a workspaces idea from the saved workspaces", async () => {
    const { latest } = show({ config: { leaders: [{ ...main, name: "Leader 2", items: [] }] } });
    fireEvent.click(screen.getByRole("button", { name: /^Workspaces/ }));
    expect(await screen.findByText("Workspaces filled with 1 key. Change any of them.")).toBeInTheDocument();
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
    expectLeader("Main");
    // At the top ⌫ does nothing.
    fireEvent.keyDown(document.body, { key: "Backspace" });
    expect(here()).toHaveTextContent("Main");

    fireEvent.click(within(tree()).getByRole("button", { name: "Terminal" }));
    expect(here()).toHaveTextContent("Tools");
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Terminal");
    expect(screen.getByRole("button", { name: "Add to Tools" })).toBeInTheDocument();
    fireEvent.click(within(crumbs()).getByRole("button", { name: "Main" }));
    expect(here()).toHaveTextContent("Main");
    expectLeader("Main");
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
    expectLeader("Main");
    // How it opens edits the leader in its dialogue, on its key.
    expect(within(dialog()).getByRole("button", { name: /Main leader key/ })).toHaveFocus();
    fireEvent.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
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
    expect(latest()[0].items[3]).toEqual({ type: "submenu", key: "b", autoLabel: true, label: "New menu", items: [] });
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
    expect(await screen.findByText("Deleted Chat.")).toBeInTheDocument();
    expect(latest()[0].items.map((item) => item.key)).toEqual(["m", "d"]);
    expectLeader("Main");

    // Deleting inside a menu selects the menu.
    fireEvent.click(within(tree()).getByRole("button", { name: "Terminal" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    fireEvent.click(within(inspector()).getByRole("button", { name: "Delete" }));
    expect(latest()[0].items[0]).toMatchObject({ key: "m", items: [{ key: "e" }] });
    expect(within(inspector()).getByLabelText("Label")).toHaveValue("Tools");
  });

  it("renames a leader in its dialogue, lets you try it only while saved, and removes it", async () => {
    const { calls, latest } = show();
    fireEvent.click(within(inspector()).getByRole("button", { name: "Try it" }));
    await waitFor(() => expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "open", leaderId: "main" } } }));

    fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
    expect(within(dialog()).getByRole("button", { name: "Try it" })).toBeEnabled();
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: "Apps" } });
    // Nothing reaches the page until you confirm.
    expect(latest()).toEqual([]);
    expect(within(dialog()).getByRole("button", { name: "Try it" })).toBeDisabled();
    fireEvent.click(within(dialog()).getByRole("button", { name: "Done" }));
    expect(latest()[0].name).toBe("Apps");
    expect(rowOf("Apps")).toBeInTheDocument();
    expect(within(inspector()).getByRole("button", { name: "Try it" })).toBeDisabled();

    fireEvent.click(within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: "Edit Apps" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Remove leader" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Remove" }));
    expect(await screen.findByText("Removed Apps.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(latest().map((leader) => leader.id)).toEqual(["code"]);
    expectLeader("Code");
  });

  it("edits another leader from its row without switching, and needs a name to confirm", () => {
    const { latest } = show();
    fireEvent.click(within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: "Edit Code" }));
    expect(within(dialog()).getByLabelText("Leader name")).toHaveValue("Code");
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: " " } });
    expect(within(dialog()).getByText("Name this leader.")).toBeInTheDocument();
    expect(within(dialog()).getByRole("button", { name: "Done" })).toBeDisabled();
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: "Editor" } });
    fireEvent.click(within(dialog()).getByRole("button", { name: "Done" }));
    expect(latest().map((leader) => leader.name)).toEqual(["Main", "Editor"]);
    expectLeader("Main");
  });

  it("cancels the dialogue without changing anything and gives focus back", () => {
    const { edits } = show();
    const editCode = within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: "Edit Code" });
    editCode.focus();
    fireEvent.click(editCode);
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: "Changed" } });
    fireEvent.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(editCode).toHaveFocus();

    // Esc and the close button cancel too, and so does Cancel on a new leader.
    fireEvent.click(editCode);
    fireEvent.keyDown(within(dialog()).getByLabelText("Leader name"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
    expect(within(dialog()).queryByRole("button", { name: "Remove leader" })).not.toBeInTheDocument();
    fireEvent.click(within(dialog()).getByRole("button", { name: "Close" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(edits).not.toHaveBeenCalled();
    expect(screen.getAllByRole("button", { name: /^Edit (Main|Code)$/ })).toHaveLength(2);
  });

  it("records Hold Tab in the dialogue, keeps focus on the key and ends recording on cancel", async () => {
    const { calls, latest } = show();
    fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
    fireEvent.click(within(dialog()).getByRole("radio", { name: "Hold" }));
    const key = within(dialog()).getByRole("button", { name: /Main leader key/ });

    // Outside recording, Tab is ordinary navigation and records nothing.
    fireEvent.keyDown(key, { code: "Tab", key: "Tab" });
    expect(within(dialog()).getByRole("button", { name: /Main leader key: Hold Ctrl\+Alt\+Space/ })).toBeInTheDocument();

    fireEvent.click(key);
    const listening = await within(dialog()).findByRole("button", { name: /^Listening/ });
    expect(listening).toHaveFocus();
    // While recording, Tab is the key: it neither moves focus nor leaves the dialogue.
    fireEvent.keyDown(listening, { code: "Tab", key: "Tab" });
    expect(within(dialog()).getByRole("button", { name: "Main leader key: Hold Tab. Click, then press a key." })).toHaveFocus();
    expect(within(dialog()).getByRole("button", { name: "Tab" })).toHaveAttribute("aria-pressed", "true");
    await waitFor(() => expect(calls).toContainEqual({ cmd: "leader_request", payload: { request: { kind: "recordTrigger", enabled: false } } }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Done" }));
    expect(latest()[0].trigger).toEqual({ key: "Tab", mode: "hold", holdMs: 300 });
    expect(rowOf("Main")).toHaveTextContent("Hold 0.3 s");
    expect(within(inspector()).getByText("Hold Tab for 0.3 s")).toBeInTheDocument();

    // Esc stops a recording without closing the dialogue; closing it while listening ends recording.
    fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: /Main leader key/ }));
    fireEvent.keyDown(await within(dialog()).findByRole("button", { name: /^Listening/ }), { code: "Escape", key: "Escape" });
    expect(dialog()).toBeInTheDocument();
    const before = calls.filter(({ payload }) => JSON.stringify(payload).includes('"enabled":false')).length;
    fireEvent.click(within(dialog()).getByRole("button", { name: /Main leader key/ }));
    await within(dialog()).findByRole("button", { name: /^Listening/ });
    fireEvent.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(calls.filter(({ payload }) => JSON.stringify(payload).includes('"enabled":false')).length).toBeGreaterThan(before));
    expect(latest()[0].trigger.key).toBe("Tab");
  });

  it("keeps a reload from disk when the dialogue confirms over it", () => {
    const added: MenuItem = { ...term, key: "z" };
    const { latest } = show({ outside: { leaders: [{ ...main, items: [...main.items, added] }, code] } });
    fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: "Apps" } });
    // Another app adds an item to Main while the dialogue is open.
    fireEvent.click(screen.getByRole("button", { name: "Reload from disk" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Done" }));
    expect(latest()[0]).toMatchObject({ name: "Apps", trigger: main.trigger });
    expect(latest()[0].items.map((item) => item.key)).toEqual(["a", "m", "d", "z"]);
  });

  it("says so when the leader being edited was removed outside Gimbal", async () => {
    const { edits } = show({ outside: { leaders: [code] } });
    fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
    fireEvent.change(within(dialog()).getByLabelText("Leader name"), { target: { value: "Apps" } });
    fireEvent.click(screen.getByRole("button", { name: "Reload from disk" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Done" }));
    expect(await screen.findByText("Main was removed outside Gimbal, so your changes to it weren't kept.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(edits).not.toHaveBeenCalled();
  });

  it("draws no empty divider in the dialogue", () => {
    show();
    for (const open of ["Edit leader", "Add leader"]) {
      fireEvent.click(screen.getAllByRole("button", { name: open })[0]);
      expect(within(dialog()).queryByRole("separator")).not.toBeInTheDocument();
      expect(within(dialog()).getByText("Key hints in this menu")).toBeInTheDocument();
      fireEvent.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    }
  });

  it("keeps ⌫ in the dialogue from walking the map", () => {
    show({ focus: { leaderId: "main", keys: ["m", "t"] } });
    expect(here()).toHaveTextContent("Tools");
    fireEvent.click(within(screen.getByRole("list", { name: "Leaders" })).getByRole("button", { name: "Edit Main" }));
    fireEvent.keyDown(within(dialog()).getByRole("button", { name: "Cancel" }), { key: "Backspace" });
    expect(here()).toHaveTextContent("Tools");
  });

  it("chooses Tab directly for a new Tap leader", async () => {
    const { latest } = show();
    fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
    expect(within(dialog()).queryByRole("group", { name: "Or choose a key" })).not.toBeInTheDocument();
    fireEvent.click(within(dialog()).getByRole("radio", { name: "Tap" }));
    fireEvent.click(within(within(dialog()).getByRole("group", { name: "Or choose a key" })).getByRole("button", { name: "Tab" }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Add leader" }));
    expect(await screen.findByText("Added Leader 3.")).toBeInTheDocument();
    expect(latest()[2]).toMatchObject({ name: "Leader 3", trigger: { key: "Tab", mode: "tap" } });
  });
});

it("opens Hyper settings independently of adding a leader", () => {
  show({ host: { platform: "macos", wayland: false }, config: { leaders: [] }, leaderStatus: {
    ...status, hyper: { supported: true, enabled: false, active: false, error: null },
  } });
  fireEvent.click(screen.getByRole("button", { name: "Configure Hyper key" }));
  const hyper = screen.getByRole("dialog", { name: "Configure Hyper key" });
  expect(within(hyper).getByLabelText("Hyper Key")).toBeInTheDocument();
  fireEvent.click(within(hyper).getByRole("button", { name: "Cancel" }));
  fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
  expect(within(screen.getByRole("dialog", { name: "Add leader" })).queryByRole("switch", { name: /Hyper/ })).toBeNull();
});

it("resizes the panels independently and remembers their widths", () => {
  localStorage.clear();
  show();
  const left = screen.getByRole("separator", { name: "Resize leaders" });
  const right = screen.getByRole("separator", { name: "Resize inspector" });
  fireEvent.keyDown(left, { key: "ArrowRight" });
  fireEvent.keyDown(right, { key: "ArrowLeft" });
  expect(left).toHaveAttribute("aria-valuenow", "316");
  expect(right).toHaveAttribute("aria-valuenow", "476");
  expect(localStorage.getItem("gimbal.leaderCuts.inspectorWidth")).toBe("476");
  fireEvent.keyDown(left, { key: "Home" });
  expect(left).toHaveAttribute("aria-valuenow", "190");
  fireEvent.doubleClick(left);
  fireEvent.doubleClick(right);
  expect(left).toHaveAttribute("aria-valuenow", "300");
  expect(right).toHaveAttribute("aria-valuenow", "460");
});

it("gives the keyboard map more of the page with the splitter under it, and remembers it", () => {
  localStorage.clear();
  show();
  const split = screen.getByRole("separator", { name: "Resize keyboard map" });
  const page = split.parentElement;
  expect(page?.style.getPropertyValue("--band")).toBe("0.65");
  fireEvent.keyDown(split, { key: "ArrowDown", shiftKey: true });
  expect(split).toHaveAttribute("aria-valuenow", "73");
  expect(page?.style.getPropertyValue("--band")).toBe("0.73");
  expect(localStorage.getItem("gimbal.leaderCuts.mapHeight")).toBe("0.73");
  cleanup();
  show();
  expect(screen.getByRole("separator", { name: "Resize keyboard map" })).toHaveAttribute("aria-valuenow", "73");
});

it("folds the Details column to a rail and remembers it", () => {
  localStorage.clear();
  show();
  fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
  expect(screen.queryByRole("complementary", { name: "Inspector" })).toBeNull();
  expect(screen.queryByRole("separator", { name: "Resize inspector" })).toBeNull();
  expect(localStorage.getItem("gimbal.leaderCuts.inspectorFolded")).toBe("true");
  expect(screen.getByRole("button", { name: "Show details" })).toHaveFocus();
  cleanup();

  show();
  const rail = screen.getByRole("button", { name: "Show details" });
  expect(rail).toHaveAttribute("aria-expanded", "false");
  // Opening Leader Cuts with the column folded leaves focus where it was.
  expect(rail).not.toHaveFocus();
  fireEvent.click(rail);
  expect(screen.getByRole("button", { name: "Hide details" })).toHaveFocus();
  expect(screen.getByRole("complementary", { name: "Inspector" })).toBeInTheDocument();
  expect(screen.getByRole("separator", { name: "Resize inspector" })).toBeInTheDocument();
  expect(localStorage.getItem("gimbal.leaderCuts.inspectorFolded")).toBe("false");
});

it("opens with the default width and an open Details column when storage fails", () => {
  const read = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  show();
  expect(screen.getByRole("separator", { name: "Resize inspector" })).toHaveAttribute("aria-valuenow", "460");
  fireEvent.click(screen.getByRole("button", { name: "Hide details" }));
  expect(screen.getByRole("button", { name: "Show details" })).toBeInTheDocument();
  read.mockRestore();
  write.mockRestore();
});

it("saves changes automatically until the switch is turned off, and remembers it", async () => {
  show();
  const autosave = screen.getByRole("switch", { name: "Save changes automatically" });
  expect(autosave).toHaveAttribute("aria-checked", "true");
  // The status sits under the switch in the leaders column, not in the map's header.
  const leadersColumn = screen.getByRole("complementary", { name: "Leaders" });
  expect(within(leadersColumn).getByText("Saved")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Keyboard map" })).queryByText("Saved")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
  fireEvent.click(within(dialog()).getByRole("button", { name: "Add leader" }));
  expect(await screen.findByText("Added Leader 3.")).toBeInTheDocument();
  expect(screen.getByText("Saving…")).toBeInTheDocument();

  fireEvent.click(autosave);
  expect(autosave).toHaveAttribute("aria-checked", "false");
  expect(localStorage.getItem("gimbal.leaderCuts.autosave")).toBe("off");
  expect(screen.queryByText("Saving…")).not.toBeInTheDocument();
  fireEvent.click(rowOf("Leader 3"));
  fireEvent.click(within(inspector()).getByRole("button", { name: "Edit leader" }));
  fireEvent.click(within(dialog()).getByRole("button", { name: "Remove leader" }));
  fireEvent.click(within(dialog()).getByRole("button", { name: "Remove" }));
  expect(await screen.findByText("Removed Leader 3. Save to keep it removed.")).toBeInTheDocument();
  cleanup();

  show();
  expect(screen.getByRole("switch", { name: "Save changes automatically" })).toHaveAttribute("aria-checked", "false");
  fireEvent.click(screen.getByRole("button", { name: "Add leader" }));
  fireEvent.click(within(dialog()).getByRole("button", { name: "Add leader" }));
  expect(await screen.findByText("Added Leader 3. Save to keep it.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("switch", { name: "Save changes automatically" }));
  expect(localStorage.getItem("gimbal.leaderCuts.autosave")).toBe("on");
});
