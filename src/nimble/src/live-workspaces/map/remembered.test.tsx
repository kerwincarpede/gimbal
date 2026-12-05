import { fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ManagementStatus, NamedWorkspace } from "../api";
import DesktopMap from "./DesktopMap";
import MapPane from "./Panes";
import { forgetKnownDisplay, forgetRule, knownDisplays, notConnected, noteDisplays } from "./remembered";

const builtIn = { id: "1", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } };
const hisense = { id: "H1", name: "HISENSE", primary: false, workArea: { x: 1512, y: 0, width: 3840, height: 2160 } };
const row = (name: string, display: string): NamedWorkspace =>
  ({ name, color: null, display, enter: [], leave: [], keys: [], benches: [], commands: [] });
const rows = [row("Code", "H1"), row("Mail", "")];
const tiling = { displays: [{ id: "H1", layout: "accordion" as const, inner: 4 }] };
const unplugged: ManagementStatus = { ownership: "manager", displays: [builtIn] };

describe("remembered displays", () => {
  beforeEach(() => localStorage.clear());

  it("keeps a display's settings while it's unplugged and lists it until forgotten", () => {
    noteDisplays([builtIn, hisense]);
    noteDisplays([builtIn, { ...hisense, name: "HISENSE 55" }]);
    expect(knownDisplays()).toEqual([{ id: "1", name: "Built-in" }, { id: "H1", name: "HISENSE 55" }]);
    expect(notConnected(knownDisplays(), { ownership: "manager", displays: [builtIn, hisense] }, tiling, rows)).toEqual([]);
    const away = notConnected(noteDisplays([builtIn]), unplugged, tiling, rows);
    expect(away).toEqual([{ id: "H1", name: "HISENSE 55", workspaces: ["Code"], layout: true, gaps: true, bar: false }]);
    expect(notConnected(knownDisplays(), unplugged, null, [], ["H1", "LG-7"])).toEqual([
      { id: "H1", name: "HISENSE 55", workspaces: [], layout: false, gaps: false, bar: true },
      { id: "LG-7", name: "LG-7", workspaces: [], layout: false, gaps: false, bar: true },
    ]);
    expect(notConnected(knownDisplays(), unplugged, null, [row("Mail", "")])).toEqual([]);
    expect(forgetRule(tiling, away[0])).toEqual({});
    expect(forgetRule({ displays: [...tiling.displays, { name: "LG", inner: 2 }] }, away[0])).toEqual({ displays: [{ name: "LG", inner: 2 }] });
    forgetKnownDisplay("H1");
    expect(knownDisplays()).toEqual([{ id: "1", name: "Built-in" }]);
  });

  it("ignores a broken list", () => {
    localStorage.setItem("nimble.workspaces.knownDisplays", "{");
    expect(knownDisplays()).toEqual([]);
    localStorage.setItem("nimble.workspaces.knownDisplays", "[{\"id\":1}]");
    expect(knownDisplays()).toEqual([]);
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
