import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import type { LiveWorkspaceRequest, ManagementStatus, NamedWorkspace, WorkspaceSnapshot } from "../api";
import DesktopMap from "./DesktopMap";
import MapPane from "./Panes";
import { forgetRule, notConnected } from "./remembered";

const builtIn = { id: "1", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } };
const hisense = { id: "H1", name: "HISENSE", primary: false, workArea: { x: 1512, y: 0, width: 3840, height: 2160 } };
const row = (name: string, display: string): NamedWorkspace =>
  ({ name, color: null, display, enter: [], leave: [], keys: [], benches: [], commands: [] });
const rows = [row("Code", "H1"), row("Mail", "")];
const tiling = { displays: [{ id: "H1", layout: "accordion" as const, inner: 4 }] };
const unplugged: ManagementStatus = { ownership: "manager", displays: [builtIn] };
const EARLIER = "nimble.workspaces.knownDisplays";

async function fresh() {
  vi.resetModules();
  return import("./remembered");
}

function backend() {
  const actions: LiveWorkspaceRequest[] = [];
  const calls = mockCommands({
    live_workspace_request: ({ request }) => {
      actions.push(request);
      return {} as WorkspaceSnapshot;
    },
  });
  return { actions, calls };
}

describe("remembered displays", () => {
  beforeEach(() => localStorage.clear());

  it("lists the names Nimble saved on this Mac with the connected ones, and forgets through the backend", async () => {
    const { knownDisplays, noteDisplays, forgetKnownDisplay } = await fresh();
    const { actions } = backend();
    const saved: ManagementStatus = { ...unplugged, knownDisplays: [{ id: "1", name: "Built-in" }, { id: "H1", name: "HISENSE 55" }] };
    expect(knownDisplays(saved)).toEqual(saved.knownDisplays);
    expect(knownDisplays(unplugged)).toEqual([]);
    expect(noteDisplays({ ownership: "manager", displays: [{ ...builtIn, name: "Retina" }, hisense] })).toEqual([
      { id: "1", name: "Retina" }, { id: "H1", name: "HISENSE" },
    ]);
    expect(noteDisplays({ ...saved, displays: [builtIn, { ...hisense, id: "LG", name: "LG" }] })).toEqual([
      { id: "1", name: "Built-in" }, { id: "H1", name: "HISENSE 55" }, { id: "LG", name: "LG" },
    ]);
    expect(notConnected(knownDisplays(saved), { ownership: "manager", displays: [builtIn, hisense] }, tiling, rows)).toEqual([]);
    const away = notConnected(noteDisplays(saved), unplugged, tiling, rows);
    expect(away).toEqual([{ id: "H1", name: "HISENSE 55", workspaces: ["Code"], layout: true, gaps: true, bar: false }]);
    expect(notConnected(knownDisplays(saved), unplugged, null, [], ["H1", "LG-7"])).toEqual([
      { id: "H1", name: "HISENSE 55", workspaces: [], layout: false, gaps: false, bar: true },
      { id: "LG-7", name: "LG-7", workspaces: [], layout: false, gaps: false, bar: true },
    ]);
    expect(notConnected(knownDisplays(saved), unplugged, null, [row("Mail", "")])).toEqual([]);
    expect(forgetRule(tiling, away[0], knownDisplays(saved))).toEqual({});
    expect(forgetRule({ displays: [...tiling.displays, { name: "LG", inner: 2 }] }, away[0], knownDisplays(saved))).toEqual({ displays: [{ name: "LG", inner: 2 }] });
    await forgetKnownDisplay("H1");
    expect(actions).toEqual([{ kind: "manage", action: { forgetDisplay: "H1" } }]);
  });

  it("keeps a reconnected monitor's name rule when its former ID is forgotten", () => {
    const known = [{ id: "H1", name: "HISENSE" }, { id: "H2", name: "HISENSE" }];
    const settings = { displays: [{ name: "HISENSE", inner: 4 }, { id: "H1", inner: 2 }] };
    const status = { ...unplugged, displays: [builtIn, { ...hisense, id: "H2" }] };
    expect(notConnected(known, status, { displays: [settings.displays[0]] }, [row("Code", "HISENSE")])).toEqual([]);
    expect(forgetRule(settings, known[0], known)).toEqual({ displays: [{ name: "HISENSE", inner: 4 }] });
    expect(notConnected(known, unplugged, settings, [row("Code", "HISENSE")])).toEqual([
      { id: "H1", name: "HISENSE", workspaces: [], layout: false, gaps: true, bar: false },
    ]);
  });

  it("moves names kept in this browser to the backend once and keeps showing them meanwhile", async () => {
    const { noteDisplays, moveEarlierDisplays, forgetKnownDisplay } = await fresh();
    const { actions } = backend();
    localStorage.setItem(EARLIER, JSON.stringify([{ id: "H1", name: "HISENSE" }, { id: 2 }]));
    expect(noteDisplays(unplugged)).toEqual([{ id: "H1", name: "HISENSE" }, { id: "1", name: "Built-in" }]);
    noteDisplays(unplugged);
    await moveEarlierDisplays();
    await waitFor(() => expect(localStorage.getItem(EARLIER)).toBeNull());
    expect(actions).toEqual([{ kind: "manage", action: { rememberDisplays: [{ id: "H1", name: "HISENSE" }] } }]);
    void forgetKnownDisplay("H1");
    expect(noteDisplays(unplugged)).toEqual([{ id: "1", name: "Built-in" }]);
  });

  it("drops a broken earlier list and tries again after a failed move", async () => {
    const { moveEarlierDisplays } = await fresh();
    const { actions } = backend();
    localStorage.setItem(EARLIER, "{");
    expect(await moveEarlierDisplays()).toBeNull();
    expect(localStorage.getItem(EARLIER)).toBeNull();
    expect(await moveEarlierDisplays()).toBeNull();
    expect(actions).toEqual([]);

    let fail = true;
    mockCommands({
      live_workspace_request: ({ request }) => {
        actions.push(request);
        if (fail) throw new Error("Window management is starting.");
        return {} as WorkspaceSnapshot;
      },
    });
    localStorage.setItem(EARLIER, JSON.stringify([{ id: "H1", name: "HISENSE" }]));
    expect(await moveEarlierDisplays()).toBeNull();
    expect(localStorage.getItem(EARLIER)).not.toBeNull();
    fail = false;
    expect(await moveEarlierDisplays()).toEqual({});
    expect(localStorage.getItem(EARLIER)).toBeNull();
    expect(actions).toHaveLength(2);
  });

  it("draws the Not connected row and forgets from its pane", () => {
    const away = [{ id: "H1", name: "HISENSE", workspaces: ["Code"], layout: true, gaps: false, bar: true }];
    const onSelect = vi.fn();
    render(<DesktopMap status={unplugged} rows={rows} tiling={tiling} platform="linux" selection={{ kind: "desktop" }}
      barOn paused={false} onSelect={onSelect} away={away} />);
    const region = screen.getByRole("region", { name: "Not connected" });
    fireEvent.click(within(region).getByRole("button", { name: /HISENSE.*1 Workspace waits/ }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "display", display: "H1" });

    const onForget = vi.fn();
    render(<MapPane status={unplugged} rows={rows} tiling={tiling} macos saveStatus={null} onCreate={vi.fn()} onSelect={onSelect}
      selection={{ kind: "display", display: "H1" }} away={away} onForget={onForget} />);
    expect(screen.getByRole("heading", { name: "HISENSE" })).toBeVisible();
    expect(screen.getByText(/^Not connected\. Nimble keeps these settings/)).toBeVisible();
    expect(screen.getByText("Code waits on Built-in")).toBeVisible();
    expect(screen.getByText("Its bar layout and readings")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Forget…" }));
    const dialog = screen.getByRole("dialog", { name: "Forget HISENSE?" });
    expect(dialog).toHaveTextContent("Nimble forgets its own layout and its bar layout and readings. Code moves to the main display.");
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(onForget).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Forget…" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Forget" }));
    expect(onForget).toHaveBeenCalledWith(away[0]);
  });
});
