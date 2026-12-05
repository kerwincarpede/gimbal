import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ManagementStatus, NamedWorkspace } from "../api";
import DesktopMap from "./DesktopMap";
import MapPane from "./Panes";
import { mockCommands } from "../../test/mockCommands";

const status: ManagementStatus = {
  ownership: "manager",
  displays: [
    { id: "1", name: "Built-in", primary: true, builtIn: true, workArea: { x: 0, y: 0, width: 1512, height: 945 } },
    { id: "2", name: "DELL", primary: false, workArea: { x: 1512, y: 0, width: 1080, height: 1920 } },
  ],
};
const row = (name: string, display: string): NamedWorkspace =>
  ({ name, color: null, display, enter: [], leave: [], keys: [], benches: [], commands: [] });
const rows = [row("Mail", ""), row("Design", "DELL")];

describe("DesktopMap", () => {
  it("names every part and selects it", () => {
    const onSelect = vi.fn();
    render(<DesktopMap status={status} rows={rows} tiling={{ displays: [{ id: "2", layout: "accordion" }] }} platform="macos"
      selection={{ kind: "desktop" }} barOn paused={false} onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("button", { name: "DELL" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "display", display: "2" });
    fireEvent.click(screen.getByRole("button", { name: "Workspace bar on DELL" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "bar", display: "2" });
    fireEvent.click(screen.getByRole("button", { name: "Clock on DELL" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "barPart", part: "clock", display: "2" });
    fireEvent.click(screen.getAllByRole("button", { name: "Focus highlight" })[0]);
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "focus" });
    fireEvent.click(screen.getByRole("button", { name: "Layout on DELL" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "layout", display: "2" });
    fireEvent.click(screen.getByRole("button", { name: "Design, Workspace 2" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "workspace", workspace: "Design", index: 1 });
    expect(screen.getByRole("list", { name: "Workspaces on Built-in" })).toHaveTextContent("Mail");
  });

  it("keeps Workspaces on the correct shelf when monitors share a label", () => {
    const displays = [status.displays[0], status.displays[1], {
      ...status.displays[1], id: "3", workArea: { ...status.displays[1].workArea, x: 2592 },
    }];
    render(<DesktopMap status={{ ...status, displays }} rows={[row("Design", "3"), row("Mail", "DELL")]}
      tiling={null} platform="macos" selection={{ kind: "desktop" }} barOn paused={false} onSelect={vi.fn()} />);
    const shelves = screen.getAllByRole("list", { name: "Workspaces on DELL" });
    expect(shelves[0]).not.toHaveTextContent("Design");
    expect(shelves[1]).toHaveTextContent("Design");
    expect(screen.getByRole("list", { name: "Workspaces on Built-in" })).toHaveTextContent("Mail");
  });

  it("removes and restores the numbers on the display a Workspace moves from", () => {
    const map = (workspaces: NamedWorkspace[]) => <DesktopMap status={status} rows={workspaces} tiling={null}
      platform="macos" selection={{ kind: "desktop" }} barOn paused={false} onSelect={vi.fn()} />;
    const { rerender } = render(map(rows));
    expect(screen.getByRole("button", { name: "Workspace numbers on DELL" })).toHaveTextContent("2");
    rerender(map([rows[0], row("Design", "Built-in")]));
    expect(screen.queryByRole("button", { name: "Workspace numbers on DELL" })).toBeNull();
    expect(screen.getByRole("button", { name: "Clock on DELL" })).toBeVisible();
    rerender(map(rows));
    expect(screen.getByRole("button", { name: "Workspace numbers on DELL" })).toHaveTextContent("2");
  });

  it("draws a dashed strip while the bar is off and hides the bar off macOS", () => {
    const onSelect = vi.fn();
    const { rerender } = render(<DesktopMap status={status} rows={rows} tiling={null} platform="macos"
      selection={{ kind: "focus" }} barOn={false} paused onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("button", { name: /Workspace bar is off on DELL/ }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "bar", display: "2" });
    expect(screen.getAllByRole("button", { name: "Focus highlight" })[0]).toHaveClass("paused");
    rerender(<DesktopMap status={status} rows={rows} tiling={null} platform="windows"
      selection={{ kind: "desktop" }} barOn paused={false} onSelect={onSelect} />);
    expect(screen.queryByRole("button", { name: /Workspace bar/ })).toBeNull();
  });
});

describe("DesktopMap with live windows", () => {
  it("draws the showing Workspace's windows with their apps, and says when a display has none", () => {
    const live: ManagementStatus = { ...status, enabled: true, workspaces: [
      { name: "Mail", displayId: "1", fallback: false, active: true, focused: true, members: 2, parked: 0, apps: ["Safari", ""] },
      { name: "Design", displayId: "2", fallback: false, active: true, focused: false, members: 0, parked: 0, apps: [] },
    ] };
    render(<DesktopMap status={live} rows={[{ ...rows[0], layout: "tiles" }, rows[1]]} tiling={null} platform="macos" selection={{ kind: "desktop" }} barOn paused={false} onSelect={vi.fn()} />);
    expect(screen.getAllByRole("button", { name: "Focus highlight" })[0]).toHaveTextContent("Safari");
    expect(screen.getByRole("button", { name: "Window window on Built-in" })).toBeInTheDocument();
    expect(screen.getByText("No windows on Design")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Sample window/ })).toBeNull();
  });
});

describe("DesktopMap around the displays", () => {
  it("dims hidden readings, sums up the displays and clears the selection", () => {
    const onSelect = vi.fn();
    render(<DesktopMap status={status} rows={rows} tiling={null} platform="macos" selection={{ kind: "focus" }} barOn paused={false}
      onSelect={onSelect} hiddenReadings={{ "2": ["memory"] }} />);
    expect(screen.getByRole("button", { name: "Memory on DELL, hidden" })).toHaveClass("off");
    expect(screen.getByRole("button", { name: "Memory on Built-in" })).not.toHaveClass("off");
    expect(screen.getByText("2 displays · Built-in is main")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "desktop" });
  });

  it("goes to the parts the map doesn't draw, and keeps the selection when a key or shortcut is pressed", () => {
    const onSelect = vi.fn();
    const onCreate = vi.fn();
    render(<DesktopMap status={status} rows={rows} tiling={null} platform="macos" selection={{ kind: "desktop" }} barOn={false} paused={false}
      onSelect={onSelect} onCreate={onCreate} />);
    expect(screen.queryByRole("button", { name: "Clear selection" })).toBeNull();
    const nav = within(screen.getByRole("navigation", { name: "Next actions" }));
    fireEvent.click(nav.getByRole("button", { name: "Workspace bar · Off" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "bar", display: null });
    fireEvent.click(nav.getByRole("button", { name: "Focus highlight" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "focus" });
    for (const [name, page] of [["Layout and spacing", "layout"], ["Keys", "keys"], ["App rules", "rules"], ["Events", "events"]] as const) {
      fireEvent.click(nav.getByRole("button", { name }));
      expect(onSelect).toHaveBeenLastCalledWith({ kind: "setup", page });
    }
    fireEvent.click(nav.getByRole("button", { name: "New Workspace" }));
    expect(onCreate).toHaveBeenLastCalledWith({});
    fireEvent.click(screen.getByRole("button", { name: "⌥3: free" }));
    expect(onCreate).toHaveBeenLastCalledWith({ digit: "3" });
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "setup", page: "events" });
  });

  it("leaves out the bar shortcut off macOS", () => {
    render(<DesktopMap status={status} rows={rows} tiling={null} platform="linux" selection={{ kind: "desktop" }} barOn paused={false} onSelect={vi.fn()} />);
    expect(within(screen.getByRole("navigation", { name: "Next actions" })).queryByRole("button", { name: /Workspace bar/ })).toBeNull();
  });
});

describe("MapPane", () => {
  const base = { status, rows, tiling: null, macos: true, saveStatus: null, onCreate: vi.fn() };
  it("opens a guide-first pane for each part", async () => {
    mockCommands({ bar_settings: () => ({ enabled: true, menuBarAutoHide: true, preset: "Default", presets: [], displays: [
      { id: "2", name: "DELL", notched: false, layout: "auto", widgets: [] },
    ] }) });
    const onSelect = vi.fn();
    const { rerender } = render(<MapPane {...base} selection={{ kind: "display", display: "2" }} onSelect={onSelect} />);
    expect(screen.getByRole("heading", { name: "DELL" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Design/ }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "workspace", workspace: "Design", index: 1 });
    fireEvent.click(screen.getByRole("button", { name: "+ New Workspace" }));
    expect(base.onCreate).toHaveBeenLastCalledWith({ display: "2" });
    expect(screen.getByRole("radio", { name: "Global default · Tiles" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Tiles" })).toBeDisabled();
    rerender(<MapPane {...base} selection={{ kind: "bar", display: "2" }} onSelect={onSelect} />);
    expect(screen.getByRole("heading", { name: "Workspace bar" })).toBeVisible();
    expect(await screen.findByRole("button", { name: "Edit look…" })).toBeVisible();
    expect(screen.getByRole("button", { name: "Readings on DELL…" })).toBeVisible();
    expect(screen.getByRole("combobox", { name: "Bar layout" })).toHaveValue("auto");
    rerender(<MapPane {...base} selection={{ kind: "barPart", part: "numbers", display: "2" }} onSelect={onSelect} />);
    expect(await screen.findByRole("radiogroup", { name: "Current Workspace" })).toBeVisible();
    expect(screen.queryByRole("button", { name: /Readings/ })).toBeNull();
    rerender(<MapPane {...base} selection={{ kind: "barPart", part: "clock", display: "2" }} onSelect={onSelect} />);
    expect(screen.queryByRole("button", { name: "Edit look…" })).toBeNull();
    rerender(<MapPane {...base} selection={{ kind: "focus" }} onSelect={onSelect} />);
    expect(screen.getByRole("switch", { name: "Highlight the focused window" })).toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Presets" })).toBeVisible();
    expect(screen.getByRole("button", { name: /^When it shows/ })).toBeVisible();
    rerender(<MapPane {...base} selection={{ kind: "display", display: "2" }} barOn={false} onSelect={onSelect} />);
    expect(screen.getByRole("switch", { name: "Workspace bar" })).not.toBeChecked();
    const saveTiling = vi.fn();
    rerender(<MapPane {...base} selection={{ kind: "layout", display: "1" }} onSelect={onSelect} saveTiling={saveTiling} />);
    expect(screen.getByText(/^Shared gaps:/)).toBeVisible();
    fireEvent.click(screen.getByRole("switch", { name: "Own gaps for Built-in" }));
    expect(saveTiling.mock.calls[0][0]({})).toEqual({ displays: [{ name: "Built-in", inner: { horizontal: 8 } }] });
    rerender(<MapPane {...base} tiling={{ displays: [{ name: "Built-in", outer: { top: 30 } }] }} selection={{ kind: "layout", display: "1" }}
      onSelect={onSelect} saveTiling={saveTiling} />);
    expect(screen.getByRole("spinbutton", { name: "Built-in Top" })).toHaveValue(30);
    fireEvent.click(screen.getByRole("switch", { name: "Own gaps for Built-in" }));
    expect(saveTiling.mock.calls[1][0]({ displays: [{ name: "Built-in", outer: { top: 30 } }] })).toEqual({});
    rerender(<MapPane {...base} selection={{ kind: "desktop" }} onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("button", { name: "New Workspace" }));
    expect(base.onCreate).toHaveBeenCalled();
  });
});

describe("KeysStrip", () => {
  it("shows each key's Workspace, what other keys do, and both kinds of key", () => {
    const onSelect = vi.fn();
    const onCreate = vi.fn();
    render(<DesktopMap status={status} rows={rows} platform="macos" selection={{ kind: "desktop" }} barOn paused={false} onSelect={onSelect} onCreate={onCreate}
      tiling={{ shortcuts: { direct: { "alt+2": "workspace-switch Design", "alt+shift+1": "workspace-send-and-follow Mail", "alt+0": "balance" } } }} />);
    const keys = within(screen.getByRole("region", { name: "Workspace keys" }));
    expect(keys.getByRole("button", { name: "⌥2: switch to Design" })).toHaveTextContent("Design");
    fireEvent.click(keys.getByRole("button", { name: "⌥2: switch to Design" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "workspace", workspace: "Design", index: 1 });
    fireEvent.click(keys.getByRole("button", { name: "⌥0 evens out window sizes" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "setup", page: "keys" });
    fireEvent.click(keys.getByRole("button", { name: "⌥1: free" }));
    expect(onCreate).toHaveBeenLastCalledWith({ digit: "1" });
    fireEvent.click(keys.getByRole("radio", { name: "Send and follow" }));
    expect(keys.getByRole("button", { name: "⌥⇧1: send the window to Mail" })).toHaveTextContent("Mail");
    expect(keys.getByText("Option Shift")).toBeInTheDocument();
  });

  it("opens Keys for a free key when New Workspace isn't available", () => {
    const onSelect = vi.fn();
    render(<DesktopMap status={status} rows={rows} tiling={null} platform="macos" selection={{ kind: "desktop" }} barOn paused={false} onSelect={onSelect} />);
    fireEvent.click(screen.getByRole("button", { name: "⌥0: free" }));
    expect(onSelect).toHaveBeenLastCalledWith({ kind: "setup", page: "keys" });
  });
});

describe("the display layout pane", () => {
  it.each(["layout", "display"] as const)("sets and clears an override from the %s pane", (kind) => {
    const saveTiling = vi.fn();
    const onSelect = vi.fn();
    const { rerender } = render(<MapPane status={status} rows={rows} tiling={{ layout: "tiles" }} macos={false} saveStatus={null} onCreate={vi.fn()}
      selection={{ kind, display: "2" }} onSelect={onSelect} saveTiling={saveTiling} />);
    expect(screen.getByRole("radio", { name: "Global default · Tiles" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Zones" })).toBeDisabled();
    fireEvent.click(screen.getByRole("radio", { name: /Accordion/ }));
    const update = saveTiling.mock.calls[0][0] as (settings: object) => object;
    expect(update({ layout: "tiles" })).toEqual({ layout: "tiles", displays: [{ name: "DELL", layout: "accordion" }] });
    rerender(<MapPane status={status} rows={rows} tiling={{ layout: "tiles", displays: [{ name: "DELL", layout: "accordion" }] }} macos={false} saveStatus={null}
      onCreate={vi.fn()} selection={{ kind, display: "2" }} onSelect={onSelect} saveTiling={saveTiling} />);
    expect(screen.getByRole("radio", { name: /Accordion/ })).toBeChecked();
    fireEvent.click(screen.getByRole("radio", { name: "Global default · Tiles" }));
    const reset = saveTiling.mock.calls[1][0] as (settings: object) => object;
    expect(reset({ layout: "tiles", displays: [{ name: "DELL", layout: "accordion" }] })).toEqual({ layout: "tiles" });
  });
});
