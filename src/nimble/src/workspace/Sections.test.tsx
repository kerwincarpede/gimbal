import type { ReactNode } from "react";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { HostContext, type Host } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import type { Leader, LeaderConfig } from "../leader/types";
import { LeadersContext, type Leaders } from "../leader/useLeaders";
import { newShellCommand, type Action, type AppId, type Target } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import type { ActivityEntry, Displays, Profile, SavedLayout, WorkspaceDisplay } from "./api";
import { Activity, LeaderCutsSection, WindowsSection } from "./Sections";

const OFF: Target = { type: "unavailable" };
const FIGMA: AppId = { kind: "bundleId", id: "com.figma.Desktop" };
const figma: Action = { id: "figma", label: "Figma", targets: { macos: { type: "app", app: FIGMA }, windows: OFF, linux: OFF } };

const builtIn: WorkspaceDisplay = { id: "d1", name: "Built-in", workArea: { x: 0, y: 0, width: 1512, height: 944 }, primary: true };
const studio: WorkspaceDisplay = { id: "d2", name: "Studio", workArea: { x: 1512, y: 0, width: 2560, height: 1415 }, primary: false };
const displays: Displays = { platform: "macos", displays: [builtIn], wayland: false, unavailable: null };

function layout(ids: string[]): SavedLayout {
  return {
    platform: "macos",
    displays: ids,
    displayNames: { d1: "Built-in", d2: "Studio" },
    placements: [{ id: `p-${ids.join("")}`, itemId: "figma", title: "", displayId: ids[ids.length - 1], rect: { x: 0, y: 0, width: 50, height: 100 } }],
  };
}

const work: Profile = { id: "work", name: "Client work", items: [figma], layouts: [layout(["d1", "d2"]), layout(["d1"])] };

function leader(id: string, name: string, key: string, items: Leader["items"] = []): Leader {
  return { id, name, trigger: { key, mode: "shortcut", holdMs: 300 }, helpMode: "delayed", helpDelayMs: 2000, items };
}

const main = leader("main", "Main", "Control+Space", [
  { type: "workspace", key: "c", label: "Launch Client work", profileId: "work", mode: "activate" },
  {
    type: "submenu",
    key: "w",
    label: "Windows",
    items: [{ type: "workspace", key: "r", label: "Rearrange Client work", profileId: "work", mode: "restore" }],
  },
]);
const second = leader("second", "Second", "F5");

function leaders(config: LeaderConfig | null, edit = vi.fn()): Leaders {
  return {
    config,
    saved: config,
    status: null,
    dirty: false,
    saving: false,
    changedOutside: false,
    error: null,
    recoveredFrom: null,
    edit,
    save: async () => true,
    discard: () => {},
    reload: () => {},
  };
}

function wrap(children: ReactNode, { host = { platform: "macos", wayland: false }, value = leaders(null) }: { host?: Host; value?: Leaders } = {}) {
  return (
    <HostContext.Provider value={host}>
      <LeadersContext.Provider value={value}>
        <ToastProvider>{children}</ToastProvider>
      </LeadersContext.Provider>
    </HostContext.Provider>
  );
}

describe("Activity", () => {
  it("shows the last four runs with their outcome", async () => {
    const at = new Date(2026, 10, 3, 9, 12).getTime();
    const entries: ActivityEntry[] = [
      { at, mode: "activate", state: "finished", total: 3, done: 2, note: "Slack is not installed" },
      { at: at - 1, mode: "activate", state: "cancelled", total: 3, done: 1, note: null },
      { at: at - 2, mode: "restore", state: "finished", total: 2, done: 2, note: null },
      { at: at - 3, mode: "restore", state: "finished", total: 2, done: 1, note: "1 window stayed put" },
      { at: at - 4, mode: "activate", state: "finished", total: 1, done: 1, note: null },
    ];
    const calls = mockCommands({ workspace_request: () => entries });
    render(<Activity profileId="work" version={3} />);
    const section = screen.getByRole("region", { name: "Activity" });
    expect(await within(section).findByText("2 of 3 opened · Slack is not installed")).toBeInTheDocument();
    expect(within(section).getByText("Cancelled after 1 opened")).toBeInTheDocument();
    expect(within(section).getByText("Windows rearranged")).toBeInTheDocument();
    expect(within(section).getByText("1 window stayed put")).toBeInTheDocument();
    expect(within(section).queryByText("1 of 1 opened")).not.toBeInTheDocument();
    expect(within(section).getAllByRole("listitem")).toHaveLength(4);
    expect(calls[0].payload).toEqual({ request: { kind: "activity", profileId: "work" } });
  });

  it("says nothing has run yet when the history can't be read", async () => {
    mockCommands({
      workspace_request: () => {
        throw new Error("no history");
      },
    });
    render(<Activity profileId="work" version={0} />);
    expect(await screen.findByText("Not launched yet. Launches, switches and rearranges show up here.")).toBeInTheDocument();
  });
});

describe("WindowsSection", () => {
  it("picks the setup for the connected displays and switches between setups", () => {
    mockCommands({});
    const onAdjust = vi.fn();
    render(wrap(<WindowsSection profile={work} displays={displays} onAdjust={onAdjust} />));
    const tabs = screen.getByRole("tablist", { name: "Display setups" });
    const [both, laptop] = within(tabs).getAllByRole("tab");
    expect(laptop).toHaveAttribute("aria-selected", "true");
    expect(laptop).toHaveTextContent("connected now");
    expect(both).toHaveTextContent("Built-in + Studio2 displays");
    expect(screen.getByText("1 window placed on Built-in")).toBeInTheDocument();

    fireEvent.click(both);
    expect(both).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("1 window placed on Built-in + Studio")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Adjust…" }));
    expect(onAdjust).toHaveBeenCalled();
  });

  it("uses the first setup when no displays are known, and can't capture an empty workspace", () => {
    mockCommands({});
    const { unmount } = render(wrap(<WindowsSection profile={{ ...work, layouts: [layout(["d1", "d2"])] }} displays={null} onAdjust={() => {}} />));
    expect(screen.getByRole("tab")).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tab")).toHaveTextContent("2 displays");
    unmount();

    const onAdjust = vi.fn();
    render(wrap(<WindowsSection profile={{ id: "empty", name: "Empty", items: [] }} displays={{ ...displays, displays: [builtIn, studio] }} onAdjust={onAdjust} />));
    expect(screen.getByRole("button", { name: "Capture from what's open" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Arrange by hand…" }));
    expect(onAdjust).toHaveBeenCalled();
  });

  it("uses a compositor command on Wayland", () => {
    const wayland: Host = { platform: "linux", wayland: true };
    const onAdjust = vi.fn();
    const { unmount } = render(wrap(<WindowsSection profile={{ ...work, waylandCommand: null }} displays={null} onAdjust={onAdjust} />, { host: wayland }));
    expect(screen.getByText(/Wayland can't move other apps' windows/)).toBeInTheDocument();
    expect(screen.getByText("No compositor command yet.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add a command…" }));
    expect(onAdjust).toHaveBeenCalledTimes(1);
    unmount();

    render(wrap(<WindowsSection profile={{ ...work, waylandCommand: newShellCommand("niri msg action focus") }} displays={null} onAdjust={onAdjust} />, { host: wayland }));
    expect(screen.getByText("niri msg action focus")).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: "Trust this command" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Change command…" }));
    expect(onAdjust).toHaveBeenCalledTimes(2);
  });

  it("marks excluded placements with a kept-spot note and skips pre-ticking excluded windows in capture", async () => {
    mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind === "excludedApps") {
          return request.apps.map((app) => app.kind === "bundleId" && app.id === "com.figma.Desktop");
        }
        if (request.kind === "openWindows") {
          return {
            available: true,
            reason: null,
            displays: [builtIn],
            windows: [
              {
                id: "w1",
                app: { kind: "bundleId", id: "com.figma.Desktop" },
                appName: "Figma",
                title: "Design",
                displayId: "d1",
                rect: { x: 0, y: 0, width: 50, height: 100 },
                assignment: { state: "skipped", reason: "Excluded · not positioned" },
                excluded: true,
              },
            ],
          };
        }
        throw new Error(`Unexpected ${request.kind}`);
      },
    });
    const onChange = vi.fn();
    render(wrap(
      <WindowsSection
        profile={work}
        displays={displays}
        onChange={onChange}
        onAdjust={() => {}}
      />,
    ));
    expect(await screen.findByText("Excluded · not positioned")).toBeInTheDocument();
    expect(screen.getByText(/Saved: Left half\. Kept for if you remove the rule\./)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Update from what's open" }));
    const openList = await screen.findByRole("list", { name: "Open now" });
    const checkbox = within(openList).getByRole("checkbox");
    expect(checkbox).toBeDisabled();
    expect(checkbox).toHaveAttribute("aria-checked", "false");
    expect(screen.getByRole("button", { name: "Save chosen windows" })).toBeDisabled();
  });
});

describe("LeaderCutsSection", () => {
  it("shows every key that reaches the workspace", () => {
    const onShowLeader = vi.fn();
    render(wrap(<LeaderCutsSection profile={work} onShowLeader={onShowLeader} />, { value: leaders({ leaders: [main] }) }));
    expect(screen.getByText("launches it")).toBeInTheDocument();
    expect(screen.getByText("rearranges its windows")).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: "Show" })[1]);
    expect(onShowLeader).toHaveBeenCalledWith({ leaderId: "main", keys: ["w", "r"] });
  });

  it("prints named and numpad keys as the leader's keyboard does", () => {
    const numpad = leader("num", "Num", "F5", [
      { type: "submenu", key: "PageUp", label: "Up", items: [{ type: "workspace", key: "Numpad5", label: "Launch Client work", profileId: "work", mode: "activate" }] },
    ]);
    render(wrap(<LeaderCutsSection profile={work} onShowLeader={() => {}} />, { value: leaders({ leaders: [numpad] }), host: { platform: "windows", wayland: false } }));
    expect(screen.getByText("PgUp")).toBeInTheDocument();
    expect(screen.getByText("Num 5")).toBeInTheDocument();
    expect(screen.queryByText("Numpad5")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.change(screen.getByLabelText("Menu"), { target: { value: JSON.stringify(["PageUp"]) } });
    expect(screen.getByText("Then press F5, PgUp and the key.")).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: /^Use / })[0]);
    expect(screen.getByText(/^F5 then PgUp \S+ launches Client work\.$/)).toBeInTheDocument();
  });

  it("adds a rearrange key in a submenu of another leader", () => {
    const edit = vi.fn();
    render(wrap(<LeaderCutsSection profile={work} onShowLeader={() => {}} />, { value: leaders({ leaders: [main, second] }, edit) }));
    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    expect(screen.queryByRole("button", { name: "Add to Leader Cuts" })).not.toBeInTheDocument();

    const menu = screen.getByLabelText("Menu");
    expect(within(menu).getAllByRole("option").map((option) => option.textContent)).toEqual(["Top of the menu", "Windows"]);
    fireEvent.change(menu, { target: { value: JSON.stringify(["w"]) } });
    expect(screen.getByRole("button", { name: "r" })).toBeDisabled();
    expect(screen.getByText("Then press ⌃Space, w and the key.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("radio", { name: "Rearrange" }));
    fireEvent.click(screen.getByRole("button", { name: "Use x" }));
    const next = edit.mock.lastCall?.[0] as LeaderConfig;
    const windows = next.leaders[0].items[1];
    expect(windows.type === "submenu" && windows.items[1]).toEqual({ type: "workspace", key: "x", autoLabel: true, label: "Rearrange Client work", profileId: "work", mode: "restore" });
    expect(screen.getByText("⌃Space then w x rearranges Client work.")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.click(screen.getByRole("radio", { name: "Second · F5" }));
    expect(screen.getByLabelText("Menu")).toHaveValue("[]");
    expect(screen.getByText("Pick a free key · c is suggested")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Use c" }));
    const added = edit.mock.lastCall?.[0] as LeaderConfig;
    expect(added.leaders[1].items).toEqual([{ type: "workspace", key: "c", autoLabel: true, label: "Launch Client work", profileId: "work", mode: "activate" }]);

    // Also add a warm Switch key for the bench.
    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.click(screen.getByRole("radio", { name: "Switch" }));
    fireEvent.click(screen.getByRole("button", { name: "Use s" }));
    const switched = edit.mock.lastCall?.[0] as LeaderConfig;
    expect(switched.leaders[1].items[switched.leaders[1].items.length - 1]).toEqual({
      type: "workspace",
      key: "s",
      autoLabel: true,
      label: "Switch Client work",
      profileId: "work",
      mode: "switch",
    });
  });

  it("cancels, and sends you to Leader Cuts when there are no leaders", () => {
    const onShowLeader = vi.fn();
    const edit = vi.fn();
    const { unmount } = render(wrap(<LeaderCutsSection profile={work} onShowLeader={onShowLeader} />, { value: leaders({ leaders: [main] }, edit) }));
    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText(/Pick a free key/)).not.toBeInTheDocument();
    expect(edit).not.toHaveBeenCalled();
    unmount();

    render(wrap(<LeaderCutsSection profile={{ ...work, layouts: [] }} onShowLeader={onShowLeader} />, { value: leaders({ leaders: [] }) }));
    expect(screen.getByText("No key reaches this Bench yet.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Add to Leader Cuts" }));
    expect(screen.getByText(/You have no leaders yet/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Go to Leader Cuts" }));
    expect(onShowLeader).toHaveBeenCalledWith({ leaderId: null });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText(/You have no leaders yet/)).not.toBeInTheDocument();
  });
});
