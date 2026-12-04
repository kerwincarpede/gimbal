import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mockCommands } from "../test/mockCommands";
import BarWindow from "./BarWindow";
import { BAR_FOCUS_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, BAR_WING_FOLD_EVENT, type BarLayout, type BarPanel, type BarState, type BarWidgetSetting } from "./api";
import { systemReadingEvent, type SystemReading } from "./system/api";
import * as workspaceButtons from "./WorkspaceButtons";

function displayState(
  count: number,
  notched = true,
  layout: BarLayout = notched ? "wings" : "full",
  widgets: BarWidgetSetting[] = [],
): BarState {
  return {
    revision: 1,
    frontApp: null,
    panel: null,
    display: { id: "local", notchWidth: notched ? 160 : 0, notchHeight: notched ? 32 : 0, notchOffset: 0, layout, narrow: false, widgets },
    workspaces: {
      managing: true,
      rows: Array.from({ length: count }, (_, index) => ({
        name: index === count - 1 ? "Code" : String(index + 1),
        displayId: index < 3 ? "external" : "local",
        focused: index === count - 1,
        showing: index === 1 || index === count - 1,
        windows: index === 2 ? 0 : 2,
      })),
    },
  };
}

describe("Workspace bar", () => {
  beforeEach(() => mockWindows("bar-local"));
  it("splits slots around the camera and shows the Workspace states", async () => {
    mockCommands({ bar_state: () => displayState(7) });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    expect(bar).toHaveClass("bar-wings");
    const nav = screen.getByRole("navigation", { name: "Workspaces" });
    expect(nav.children[0].children).toHaveLength(4);
    expect(nav.children[1].children).toHaveLength(3);
    const code = screen.getByRole("button", { name: "Workspace Code" });
    expect(code).toHaveAttribute("aria-current", "true");
    expect(code).toHaveTextContent("· Code");
    expect(code).toHaveAttribute("data-occupied", "true");
    expect(screen.getByRole("button", { name: "Workspace 2" })).toHaveAttribute("data-showing-elsewhere", "true");
    expect(screen.getByRole("button", { name: "Workspace 3" })).toHaveAccessibleDescription("0 windows");
    expect(screen.getByRole("button", { name: "Workspace 3" })).not.toHaveAttribute("data-occupied");
    expect(code).not.toHaveAttribute("data-showing-elsewhere");
    expect(screen.getByRole("button", { name: "Workspace 2" })).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("button", { name: "Workspace 4" })).not.toHaveAttribute("data-showing-elsewhere");
    expect(screen.getAllByRole("button", { current: true })).toEqual([code]);
  });

  it("keeps the current Workspace visible when the last slot becomes overflow", async () => {
    const state = displayState(12);
    const calls = mockCommands({
      bar_state: () => state,
      bar_panel_open: () => null,
      bar_close: () => null,
    });
    render(<BarWindow />);
    const nav = await screen.findByRole("navigation", { name: "Workspaces" });
    expect(nav.children[0].children).toHaveLength(5);
    expect(nav.children[1].children).toHaveLength(5);
    expect(within(nav).getByRole("button", { name: "Workspace Code" })).toHaveAttribute("aria-current", "true");
    const overflow = within(nav).getByRole("button", { name: "3 more Workspaces" });
    expect(overflow).toHaveTextContent("+3");
    fireEvent.click(overflow);
    fireEvent.click(screen.getByRole("button", { name: "Close Workspace bar" }));
    await waitFor(() => {
      expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_panel_open" }));
      expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_close" }));
    });
  });

  it("switches using the manager and follows its pushed states in the full bar", async () => {
    const state = displayState(3, false);
    const calls = mockCommands({
      bar_state: () => state,
      live_workspace_request: () => { throw new Error("Could not switch"); },
    });
    render(<BarWindow />);
    expect(await screen.findByRole("main")).toHaveClass("bar-full");
    fireEvent.click(screen.getByRole("button", { name: "Workspace 2" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Could not switch");
    expect(calls).toContainEqual({
      cmd: "live_workspace_request",
      payload: { request: { kind: "manage", action: { switch: "2" } } },
    });

    await act(() => emit(BAR_STATE_EVENT, { ...state, revision: 3, workspaces: { managing: false, rows: [] } }));
    await act(() => emit(BAR_STATE_EVENT, { ...state, revision: 2 }));
    expect(screen.getByText("Window management is off")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Workspace 2" })).not.toBeInTheDocument();
  });

  it("draws a rail with the Workspaces in one column and flags narrow displays", async () => {
    const state = displayState(4, false, "rail-left");
    mockCommands({ bar_state: () => ({ ...state, display: { ...state.display, narrow: true } }) });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    expect(bar).toHaveClass("bar-rail", "bar-rail-left", "bar-narrow");
    const nav = screen.getByRole("navigation", { name: "Workspaces" });
    expect(nav.children).toHaveLength(1);
    expect(nav.children[0].children).toHaveLength(4);
    expect(bar.querySelector("hr")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Close Workspace bar" })).toBeInTheDocument();
  });

  it("leaves a rail on a notched display unsplit and hides a turned-off widget", async () => {
    mockCommands({ bar_state: () => displayState(6, true, "rail-right") });
    const { unmount } = render(<BarWindow />);
    const nav = await screen.findByRole("navigation", { name: "Workspaces" });
    expect(nav.children).toHaveLength(1);
    expect(nav.children[0].children).toHaveLength(6);
    unmount();

    mockCommands({ bar_state: () => displayState(3, true, "full", [{ id: "workspaces", enabled: false }]) });
    render(<BarWindow />);
    expect(await screen.findByRole("main")).toHaveClass("bar-full");
    expect(screen.queryByRole("navigation", { name: "Workspaces" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open Workspaces" })).toBeInTheDocument();
  });

  it("takes the keyboard on bar-focus, moves a white outline with the arrows and activates with Return", async () => {
    const calls = mockCommands({
      bar_state: () => displayState(4),
      bar_release: () => null,
      live_workspace_request: () => null,
    });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    expect(bar).not.toHaveAttribute("data-keyboard");
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    // Focus starts on the current Workspace and selection stays where it was.
    const current = screen.getByRole("button", { name: "Workspace Code" });
    expect(current).toHaveFocus();
    fireEvent.keyDown(current, { key: "ArrowRight" });
    expect(screen.getByRole("button", { name: "Workspace 1" })).toHaveFocus();
    expect(current).toHaveAttribute("aria-current", "true");
    const memory = screen.getByRole("button", { name: "Memory unavailable" });
    const cpu = screen.getByRole("button", { name: "CPU unavailable" });
    fireEvent.keyDown(document.activeElement as Element, { key: "Tab", shiftKey: true });
    expect(memory).toHaveFocus();
    fireEvent.keyDown(memory, { key: "Tab", shiftKey: true });
    expect(cpu).toHaveFocus();
    fireEvent.keyDown(cpu, { key: "Tab", shiftKey: true });
    expect(current).toHaveFocus();
    fireEvent.keyDown(current, { key: "ArrowLeft" });
    fireEvent.keyDown(document.activeElement as Element, { key: "Enter" });
    await waitFor(() => expect(calls).toContainEqual({
      cmd: "live_workspace_request",
      payload: { request: { kind: "manage", action: { switch: "3" } } },
    }));
    fireEvent.keyDown(document.activeElement as Element, { key: "Escape" });
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_release" })));
    expect(bar).not.toHaveAttribute("data-keyboard");
    expect(document.activeElement).toBe(document.body);
  });

  it("ignores keys until bar-focus gives it the keyboard", async () => {
    mockCommands({ bar_state: () => displayState(3), bar_release: () => null });
    render(<BarWindow />);
    const first = await screen.findByRole("button", { name: "Workspace 1" });
    first.focus();
    fireEvent.keyDown(first, { key: "ArrowRight" });
    expect(first).toHaveFocus();
  });

  it("activates with Space, reaches +N with End and opens the overview, and leaves on blur", async () => {
    const calls = mockCommands({
      bar_state: () => displayState(12),
      bar_release: () => null,
      bar_panel_open: () => null,
      live_workspace_request: () => null,
    });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    fireEvent.keyDown(document.activeElement as Element, { key: "Home" });
    const first = document.activeElement as HTMLElement;
    fireEvent.keyDown(first, { key: " " });
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ cmd: "live_workspace_request" })));
    // Activating gives the keyboard back.
    await waitFor(() => expect(bar).not.toHaveAttribute("data-keyboard"));
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    fireEvent.keyDown(document.activeElement as Element, { key: "End" });
    expect(screen.getByRole("button", { name: "3 more Workspaces" })).toHaveFocus();
    fireEvent.keyDown(document.activeElement as Element, { key: "Enter" });
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_panel_open" })));
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    fireEvent(window, new Event("blur"));
    await waitFor(() => expect(bar).not.toHaveAttribute("data-keyboard"));
    expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_release" }));
    expect(document.activeElement?.classList.contains("bar-slot")).toBe(false);
  });

  it("leaves with Escape when no slot has focus", async () => {
    const calls = mockCommands({
      bar_state: () => ({ ...displayState(3), workspaces: { managing: false, rows: [] } }),
      bar_release: () => null,
    });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_release" })));
    expect(bar).not.toHaveAttribute("data-keyboard");
  });

  it("leaves keyboard mode without calling back when the panel resigns key", async () => {
    const calls = mockCommands({ bar_state: () => displayState(3), bar_release: () => null });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    await act(() => emit(BAR_FOCUS_EVENT));
    await waitFor(() => expect(bar).toHaveAttribute("data-keyboard", "true"));
    await act(() => emit(BAR_RESIGNED_EVENT));
    await waitFor(() => expect(bar).not.toHaveAttribute("data-keyboard"));
    expect(document.activeElement?.classList.contains("bar-slot")).toBe(false);
    expect(calls.some((call) => call.cmd === "bar_release")).toBe(false);
  });
});


const systemReading = {
  revision: 1,
  cpuPercent: 18,
  cpuHistory: [15, 18],
  detail: null,
  memory: { usedBytes: 20_940_000_000, totalBytes: 32 * 1024 ** 3, usedPercent: 61 },
} satisfies SystemReading;

describe("Workspace bar system readings", () => {
  beforeEach(() => mockWindows("bar-local"));

  it.each([
    { layout: "wings", slot: ".bar-trailing" },
    { layout: "rail-left", slot: ".bar-rail-bottom" },
  ] as const)("shows CPU and memory in the right group on $layout, then hides memory when narrow", async ({ layout, slot }) => {
    const state = displayState(3, layout === "wings", layout);
    mockCommands({ bar_state: () => state, system_reading: () => systemReading });
    render(<BarWindow />);
    const cpu = await screen.findByRole("button", { name: "CPU: 18%" });
    const memory = screen.getByRole("button", { name: "Memory: 61%" });
    expect(cpu.closest(slot)).toContainElement(memory);

    await act(() => emit(BAR_STATE_EVENT, { ...state, revision: 2, display: { ...state.display, narrow: true } }));
    expect(cpu).toHaveAccessibleName("CPU: 18%");
    expect(memory).not.toBeInTheDocument();
  });

  it("uses the newest pushed readings even when the initial response arrives later", async () => {
    let deliverInitial: (reading: SystemReading) => void = () => {};
    const initial = new Promise<SystemReading>((resolve) => { deliverInitial = resolve; });
    const calls = mockCommands({
      bar_state: () => displayState(3),
      system_reading: () => initial,
    });
    render(<BarWindow />);
    expect(await screen.findByRole("button", { name: "CPU unavailable" })).toHaveAttribute("title", "CPU unavailable");
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "system_reading")).toBe(true));

    await act(() => emit(systemReadingEvent("bar-local"), {
      ...systemReading,
      revision: 3,
      cpuPercent: 30,
      memory: { ...systemReading.memory, usedBytes: 24_052_000_000, usedPercent: 70 },
    }));
    await act(async () => {
      deliverInitial(systemReading);
      await initial;
    });
    expect(screen.getByRole("button", { name: "CPU: 30%" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Memory: 70%" })).toBeInTheDocument();
    expect(calls.filter(({ cmd }) => cmd === "system_reading")).toHaveLength(1);
  });

  it("updates the visible display while the hidden display stays subscribed", async () => {
    mockCommands({ bar_state: () => displayState(3), system_reading: () => systemReading });
    const local = within(render(<BarWindow />).container);
    await local.findByRole("button", { name: "CPU: 18%" });
    mockWindows("bar-external");
    const external = within(render(<BarWindow />).container);
    await external.findByRole("button", { name: "CPU: 18%" });

    await act(() => emit(systemReadingEvent("bar-external"), { ...systemReading, revision: 2, cpuPercent: 25 }));
    expect(external.getByRole("button", { name: "CPU: 25%" })).toBeInTheDocument();
    expect(local.getByRole("button", { name: "CPU: 18%" })).toBeInTheDocument();

    await act(() => emit(systemReadingEvent("bar-local"), { ...systemReading, revision: 3, cpuPercent: 30 }));
    expect(local.getByRole("button", { name: "CPU: 30%" })).toBeInTheDocument();
    expect(external.getByRole("button", { name: "CPU: 25%" })).toBeInTheDocument();
  });

  it("updates CPU without re-rendering Workspace buttons", async () => {
    const renderWorkspace = vi.spyOn(workspaceButtons, "WorkspaceButton");
    try {
      mockCommands({ bar_state: () => displayState(3), system_reading: () => systemReading });
      render(<BarWindow />);
      await screen.findByRole("button", { name: "CPU: 18%" });
      expect(renderWorkspace).toHaveBeenCalled();
      renderWorkspace.mockClear();

      await act(() => emit(systemReadingEvent("bar-local"), { ...systemReading, revision: 2, cpuPercent: 30 }));
      expect(screen.getByRole("button", { name: "CPU: 30%" })).toBeInTheDocument();
      expect(renderWorkspace).not.toHaveBeenCalled();
    } finally {
      renderWorkspace.mockRestore();
    }
  });

  it("honours saved widget visibility", async () => {
    mockCommands({
      bar_state: () => displayState(3, true, "wings", [{ id: "cpu", enabled: false }]),
      system_reading: () => systemReading,
    });
    render(<BarWindow />);
    expect(await screen.findByRole("button", { name: "Memory: 61%" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^CPU/ })).not.toBeInTheDocument();
  });
});

const systemPanel: BarPanel = {
  id: "system",
  session: 2,
  width: 450,
  height: 580,
  inset: 0,
  lastStart: 400,
  overview: null,
};

const gb = (amount: number) => Math.round(amount * 1024 ** 3);
const breakdown = { appsBytes: gb(12.6), wiredBytes: gb(3.6), compressedBytes: gb(3.3), cachedBytes: gb(6.1) };
const systemDetail = {
  coreLoad: [33, null, 2],
  coreCounts: { performance: 2, efficiency: 1 },
  memory: breakdown,
  pressure: "normal",
  busiestApps: [
    { pid: 11, name: "Ghostty", cpuTenths: 124 },
    { pid: 22, name: "Zed", cpuTenths: 41 },
    { pid: 33, name: "Arc", cpuTenths: 30 },
  ],
} satisfies NonNullable<SystemReading["detail"]>;
const detailedReading: SystemReading = {
  ...systemReading,
  revision: 2,
  cpuHistory: [10, 20, 41, 18],
  memory: {
    usedBytes: breakdown.appsBytes + breakdown.wiredBytes + breakdown.compressedBytes,
    totalBytes: gb(32),
    usedPercent: 61,
  },
  detail: systemDetail,
};

describe("System panel", () => {
  beforeEach(() => mockWindows("bar-local"));

  function mockSystem(state: BarState, openActivity = () => null) {
    let revision = state.revision;
    const push = (panel: BarPanel | null) => emit(BAR_STATE_EVENT, { ...state, revision: ++revision, panel });
    const calls = mockCommands({
      bar_state: () => state,
      bar_panel_open: async () => { await push(systemPanel); return null; },
      bar_panel_close: async () => { await push(null); return null; },
      system_reading: () => systemReading,
      open_activity_monitor: openActivity,
    });
    render(<BarWindow />);
    return calls;
  }

  it.each([
    { layout: "wings", trigger: "Memory: 61%" },
    { layout: "rail-right", trigger: "CPU: 18%" },
  ] as const)("opens from $trigger on $layout and uses the same readings in both places", async ({ layout, trigger }) => {
    const state = displayState(3, layout === "wings", layout);
    const calls = mockSystem(state);
    fireEvent.click(await screen.findByRole("button", { name: trigger }));
    const panel = await screen.findByRole("dialog", { name: "System" });
    expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "system" } });

    await act(() => emit(systemReadingEvent("bar-local"), detailedReading));
    const cpu = within(panel).getByRole("region", { name: "CPU" });
    const memory = within(panel).getByRole("region", { name: "Memory" });
    const cpuSummary = screen.getByRole("button", { name: "CPU: 18%" });
    expect(cpuSummary).toHaveAttribute("title", `CPU: ${within(cpu).getByText("18%").textContent}`);
    expect(within(cpu).getByRole("img", { name: "CPU use over the last minute" })).toBeInTheDocument();
    expect(within(cpu).getByText("average 22% · peak 41%")).toBeInTheDocument();
    expect(within(cpu).getByText("2 performance · 1 efficiency")).toBeInTheDocument();
    expect(within(cpu).getByRole("img", { name: "Core 1: 33%" })).toBeInTheDocument();
    expect(within(cpu).getByRole("img", { name: "Core 2: unavailable" })).toBeInTheDocument();
    expect(within(memory).getByText("19.5")).toBeInTheDocument();
    const memorySummary = screen.getByRole("button", { name: "Memory: 61%" });
    expect(memorySummary).toHaveAttribute("title", "Memory: 61%");
    expect(within(memory).getByText("of 32 GB · 61%")).toBeInTheDocument();
    for (const label of ["Apps", "Wired", "Compressed", "Cached files", "12.6 GB", "3.6 GB", "3.3 GB", "6.1 GB"]) {
      expect(within(memory).getByText(label)).toBeInTheDocument();
    }
    expect(within(memory).getByText("Normal pressure")).toBeInTheDocument();
    const busiest = within(panel).getByRole("region", { name: "Busiest apps" });
    expect(within(busiest).getAllByRole("listitem").map((app) => app.textContent))
      .toEqual(["GhGhostty12.4%", "ZeZed4.1%", "ArArc3.0%"]);

    const launch = within(panel).getByRole("button", { name: "Open Activity Monitor" });
    fireEvent.click(launch);
    await waitFor(() => expect(calls.some(({ cmd }) => cmd === "open_activity_monitor")).toBe(true));

    await act(() => emit(systemReadingEvent("bar-local"), {
      ...detailedReading, revision: 3, cpuPercent: 25, cpuHistory: [10, 20, 41, 18, 25],
    }));
    expect(screen.getByRole("button", { name: "CPU: 25%" })).toBeInTheDocument();
    expect(within(cpu).getByText("25%")).toBeInTheDocument();
    expect(within(cpu).getByText("average 23% · peak 41%")).toBeInTheDocument();

    fireEvent.keyDown(launch, { key: "Escape" });
    await waitFor(() => expect(panel).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "CPU: 25%" })).toHaveAttribute("aria-expanded", "false");
    expect(calls.filter(({ cmd }) => cmd === "system_reading")).toHaveLength(1);
  });

  it("keeps memory available on a narrow rail with window management off", async () => {
    const state = displayState(0, false, "rail-left");
    const calls = mockSystem({
      ...state, display: { ...state.display, narrow: true }, workspaces: { managing: false, rows: [] },
    });
    await screen.findByRole("button", { name: "CPU: 18%" });
    expect(screen.queryByRole("button", { name: /^Memory/ })).not.toBeInTheDocument();
    await act(() => emit(BAR_FOCUS_EVENT));
    const cpu = screen.getByRole("button", { name: "CPU: 18%" });
    await waitFor(() => expect(cpu).toHaveFocus());
    fireEvent.keyDown(cpu, { key: "Enter" });
    const panel = await screen.findByRole("dialog", { name: "System" });
    expect(within(panel).getByRole("heading", { name: "System" })).toHaveFocus();
    expect(within(panel).getByText("of 32 GB · 61%")).toBeInTheDocument();
    expect(calls.some(({ cmd }) => cmd === "bar_release")).toBe(false);
  });

  it("leaves a System button when only Memory is enabled on a narrow display", async () => {
    const state = displayState(3, true, "wings", [{ id: "cpu", enabled: false }]);
    mockSystem({ ...state, display: { ...state.display, narrow: true } });
    const trigger = await screen.findByRole("button", { name: "Open System" });
    expect(trigger).not.toHaveTextContent("%");
    expect(screen.queryByRole("button", { name: /^CPU/ })).not.toBeInTheDocument();
    fireEvent.click(trigger);
    expect(await screen.findByRole("dialog", { name: "System" })).toBeInTheDocument();
  });

  it("follows pressure changes and shows empty and unavailable readings", async () => {
    mockSystem(displayState(3));
    fireEvent.click(await screen.findByRole("button", { name: "CPU: 18%" }));
    const panel = await screen.findByRole("dialog", { name: "System" });
    expect(within(panel).getByText("Measuring app CPU use…")).toBeInTheDocument();
    await act(() => emit(systemReadingEvent("bar-external"), detailedReading));
    expect(within(panel).getByText("Pressure unavailable")).toBeInTheDocument();

    const levels = [
      { pressure: "warning", label: "Pressure warning" },
      { pressure: "critical", label: "Critical pressure" },
    ] as const;
    for (const [index, { pressure, label }] of levels.entries()) {
      await act(() => emit(systemReadingEvent("bar-local"), {
        ...detailedReading,
        revision: 2 + index,
        detail: { ...systemDetail, pressure, busiestApps: [] },
      }));
      expect(within(panel).getByText(label)).toHaveAttribute("data-level", pressure);
    }
    expect(within(panel).getByText("No active apps")).toBeInTheDocument();
  });

  it("shows an error in the panel if Activity Monitor cannot be opened", async () => {
    mockSystem(displayState(3), () => { throw new Error("Could not start open"); });
    fireEvent.click(await screen.findByRole("button", { name: "CPU: 18%" }));
    const panel = await screen.findByRole("dialog", { name: "System" });
    fireEvent.click(within(panel).getByRole("button", { name: "Open Activity Monitor" }));
    expect(await within(panel).findByRole("alert")).toHaveTextContent("Could not open Activity Monitor");
  });
});

const longName = "A Workspace with a name too long to fit on one card";

const openPanel: BarPanel = {
  id: "overview",
  session: 2,
  width: 600,
  height: 420,
  inset: 0,
  lastStart: 400,
  overview: {
    displays: [
      { id: "external", name: "Studio Display", workspaces: [
        { name: "Showing elsewhere", showing: true, windows: 2, chord: null, tiles: [] },
      ] },
      { id: "local", name: "MacBook Display", workspaces: [
        { name: longName, showing: true, windows: 1, chord: "Alt+1",
          tiles: [{ id: 42, app: "Terminal", x: 0.25, y: 0, width: 0.75, height: 1 }] },
        { name: "Empty desk", showing: false, windows: 0, chord: null, tiles: [] },
        ...Array.from({ length: 12 }, (_, index) => ({
          name: `Other Workspace ${index + 1}`, showing: false, windows: 0, chord: null, tiles: [],
        })),
      ] },
    ],
  },
};

describe("Centre wing", () => {
  const originalAnimate = Element.prototype.animate;
  const cancel = vi.fn();
  const animate = vi.fn();
  const reveal = { id: 17, appeared: true };

  beforeEach(() => {
    mockWindows("bar-local");
    animate.mockReset().mockReturnValue({ cancel, finished: Promise.resolve() });
    Element.prototype.animate = animate;
    vi.stubGlobal("matchMedia", () => ({ matches: false }));
  });

  afterEach(() => {
    Element.prototype.animate = originalAnimate;
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  function wingState(count: number, notched: boolean, narrow = false): BarState {
    const state = displayState(count, notched, "centre-wing");
    return { ...state, display: { ...state.display, narrow, wingLimit: narrow ? 520 : 1400 }, wing: reveal };
  }

  it("measures before growing from the camera, then folds on cue and waits for both halves", async () => {
    const state = { ...wingState(7, true), wing: { ...reveal, appeared: false } };
    let width = 622;
    let resize: () => void = () => {};
    const disconnect = vi.fn();
    vi.stubGlobal("ResizeObserver", class {
      constructor(report: () => void) { resize = report; }
      observe() { /* Trigger changes explicitly. */ }
      disconnect = disconnect;
    });
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => new DOMRect(0, 0, width, 32));
    const calls = mockCommands({ bar_state: () => state, bar_wing_update: () => null });
    const { unmount } = render(<BarWindow />);
    const bar = await screen.findByRole("main");
    expect(bar.querySelector(".centre-wing")).toHaveAttribute("data-preparing");
    expect(animate).not.toHaveBeenCalled();
    await waitFor(() => expect(calls).toContainEqual({ cmd: "bar_wing_update", payload: { presentation: 17, width: 622 } }));

    await act(() => emit(BAR_STATE_EVENT, { ...state, revision: 2, wing: reveal }));
    expect(within(screen.getByRole("navigation", { name: "Workspaces, left" })).getAllByRole("button")).toHaveLength(4);
    expect(within(screen.getByRole("navigation", { name: "Workspaces, right" })).getAllByRole("button")).toHaveLength(3);
    expect(animate.mock.calls.map(([frames]) => frames[0].transform)).toEqual(["translateX(100%)", "translateX(-100%)"]);
    await act(() => { resize(); });
    expect(calls.filter(({ cmd }) => cmd === "bar_wing_update")).toHaveLength(1);
    width = 640;
    await act(() => { resize(); });
    expect(calls).toContainEqual({ cmd: "bar_wing_update", payload: { presentation: 17, width: 640 } });
    expect(animate).toHaveBeenCalledTimes(2);

    let finishFirst = () => {};
    let finishSecond = () => {};
    animate.mockReturnValueOnce({ cancel, finished: new Promise<void>((resolve) => { finishFirst = resolve; }) });
    animate.mockReturnValueOnce({ cancel, finished: new Promise<void>((resolve) => { finishSecond = resolve; }) });
    await act(() => emit(BAR_WING_FOLD_EVENT, 16));
    expect(animate).toHaveBeenCalledTimes(2);
    await act(() => emit(BAR_WING_FOLD_EVENT, 17));
    expect(animate).toHaveBeenCalledTimes(4);
    const updates = () => calls.filter(({ cmd }) => cmd === "bar_wing_update");
    await act(() => { finishFirst(); });
    expect(updates()).toHaveLength(2);
    await act(() => { finishSecond(); });
    expect(updates()[2]).toEqual({ cmd: "bar_wing_update", payload: { presentation: 17, width: undefined } });
    await act(() => emit(BAR_STATE_EVENT, { ...state, revision: 3, wing: { id: 18, appeared: true } }));
    expect(animate).toHaveBeenCalledTimes(6);
    unmount();
    expect(disconnect).toHaveBeenCalled();
  });

  it("keeps narrow external Workspaces and the overflow panel reachable without replaying the grow-out", async () => {
    const state = wingState(12, false, true);
    const updated = { ...state, revision: 2, workspaces: { ...state.workspaces, rows: [...state.workspaces.rows].reverse() } };
    const calls = mockCommands({
      bar_state: () => state,
      bar_wing_update: () => null,
      bar_panel_open: async () => {
        await emit(BAR_STATE_EVENT, { ...updated, revision: 3, panel: { ...openPanel, width: 300, lastStart: 300, inset: 0 } });
        return null;
      },
    });
    render(<BarWindow />);
    const bar = await screen.findByRole("main");
    expect(bar).toHaveClass("bar-centre-wing", "bar-narrow");
    expect(bar.querySelector("[data-panel-owner]")).not.toHaveAttribute("data-notched");
    expect(screen.getByRole("button", { name: "CPU unavailable" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Memory unavailable" })).not.toBeInTheDocument();
    await act(() => emit(BAR_STATE_EVENT, updated));
    const current = screen.getByRole("button", { name: "Workspace Code" });
    expect(current).toHaveAttribute("aria-current", "true");
    const overflow = screen.getByRole("button", { name: "3 more Workspaces" });
    vi.spyOn(overflow, "getBoundingClientRect").mockReturnValue(new DOMRect(200, 0, 30, 24));
    fireEvent.click(overflow);
    const detail = await screen.findByRole("dialog", { name: "Workspaces overview" });
    expect(detail.style.getPropertyValue("--panel-start")).toBe("65px");
    expect(overflow.closest("[data-panel-owner]")).toContainElement(current);
    expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "overview" } });
    expect(animate).toHaveBeenCalledTimes(2);
  });

  it("keeps the front app in the wing's leading half, as an icon on a narrow display, and opens its panel", async () => {
    const state = { ...wingState(4, true, true), frontApp: notes };
    const calls = mockCommands({
      bar_state: () => state,
      bar_wing_update: () => null,
      bar_panel_open: async () => {
        await emit(BAR_STATE_EVENT, { ...state, revision: 2, panel: frontAppPanel });
        return null;
      },
      menus: ({ request }) => (request.kind === "menuBar" ? [] : { accessible: true, windows: [], others: [] }) as never,
    });
    render(<BarWindow />);
    const widget = await screen.findByRole("button", { name: "Notes, front app" });
    expect(widget).not.toHaveTextContent("Notes");
    const bar = screen.getByRole("main");
    expect(bar.querySelector(".centre-wing-left")).toContainElement(widget);
    fireEvent.click(widget);
    expect(await screen.findByRole("dialog", { name: "Front app" })).toBeInTheDocument();
    expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "frontApp" } });
  });

  it("shows the wing and finishes its fold without animations under reduced motion", async () => {
    vi.stubGlobal("matchMedia", () => ({ matches: true }));
    const state = wingState(4, true);
    const calls = mockCommands({ bar_state: () => state, bar_wing_update: () => null });
    render(<BarWindow />);
    expect(await screen.findByRole("button", { name: "Close Workspace bar" })).toBeInTheDocument();
    await act(() => emit(BAR_WING_FOLD_EVENT, 17));
    expect(animate).not.toHaveBeenCalled();
    expect(calls).toContainEqual({ cmd: "bar_wing_update", payload: { presentation: 17, width: undefined } });
  });
});

describe("Workspaces overview", () => {
  beforeEach(() => mockWindows("bar-local"));

  function mockOverview(layout: BarLayout = "wings") {
    const state = displayState(12, layout === "wings", layout);
    let revision = state.revision;
    const push = (panel: BarPanel | null) => emit(BAR_STATE_EVENT, { ...state, revision: ++revision, panel });
    const calls = mockCommands({
      bar_state: () => state,
      bar_panel_open: async () => { await push(openPanel); return null; },
      bar_panel_close: async () => { await push(null); return null; },
      live_workspace_request: () => null,
    });
    render(<BarWindow />);
    return { calls, push };
  }

  it("opens from the current Workspace and lays out cards in display rows", async () => {
    const { calls } = mockOverview();
    const current = await screen.findByRole("button", { name: "Workspace Code" });
    fireEvent.click(current);
    const overview = await screen.findByRole("dialog", { name: "Workspaces overview" });
    expect(current).toHaveAttribute("aria-expanded", "true");
    expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "overview" } });
    expect(within(overview).getAllByRole("region").map((row) => row.getAttribute("aria-label")))
      .toEqual(["MacBook Display", "Studio Display"]);
    const card = within(overview).getByRole("button", { name: longName });
    expect(card).toHaveFocus();
    expect(card).toHaveAccessibleDescription("1 window, Current, ⌥1");
    expect(within(card).getByTitle(longName)).toHaveClass("bar-overview-name");
    expect(within(card).getByTitle("Terminal")).toHaveStyle({ left: "25%", width: "75%" });
    const empty = within(overview).getByRole("button", { name: "Empty desk" });
    expect(empty).toHaveAccessibleDescription("0 windows, Empty");
    expect(empty).toHaveAttribute("data-empty", "true");
    expect(within(overview).getByRole("button", { name: "Showing elsewhere" }))
      .toHaveAccessibleDescription("2 windows, Showing");
    expect(within(within(overview).getByRole("region", { name: "MacBook Display" })).getAllByRole("button")).toHaveLength(14);

    fireEvent.click(current);
    await waitFor(() => expect(overview).not.toBeInTheDocument());
  });

  it("moves along and between rows, reveals the card, and switches with Enter", async () => {
    const { calls } = mockOverview("rail-right");
    fireEvent.click(await screen.findByRole("button", { name: "3 more Workspaces" }));
    const overview = await screen.findByRole("dialog");
    const currentCard = within(overview).getByRole("button", { name: longName });
    const empty = within(overview).getByRole("button", { name: "Empty desk" });
    const showing = within(overview).getByRole("button", { name: "Showing elsewhere" });
    const scroll = vi.fn();
    showing.scrollIntoView = scroll;
    fireEvent.keyDown(currentCard, { key: "ArrowRight" });
    expect(empty).toHaveFocus();
    fireEvent.keyDown(empty, { key: "ArrowDown" });
    expect(showing).toHaveFocus();
    expect(scroll).toHaveBeenCalledWith({ block: "nearest", inline: "nearest" });
    fireEvent.keyDown(showing, { key: "ArrowUp" });
    expect(currentCard).toHaveFocus();
    fireEvent.keyDown(currentCard, { key: "Enter" });
    await waitFor(() => expect(calls).toContainEqual({
      cmd: "live_workspace_request", payload: { request: { kind: "manage", action: { switch: longName } } },
    }));
    expect(overview).not.toBeInTheDocument();
    expect(calls.findIndex(({ cmd }) => cmd === "bar_panel_close")).toBeLessThan(
      calls.findIndex(({ cmd }) => cmd === "live_workspace_request"),
    );
  });

  it("dismisses with Escape and an outside click, and switches by card click", async () => {
    const { calls } = mockOverview("full");
    const trigger = await screen.findByRole("button", { name: "3 more Workspaces" });
    fireEvent.click(trigger);
    let overview = await screen.findByRole("dialog");
    fireEvent.keyDown(document.activeElement as Element, { key: "Escape" });
    await waitFor(() => expect(overview).not.toBeInTheDocument());

    fireEvent.click(trigger);
    overview = await screen.findByRole("dialog");
    fireEvent.pointerDown(document.body);
    await waitFor(() => expect(overview).not.toBeInTheDocument());

    fireEvent.click(trigger);
    overview = await screen.findByRole("dialog");
    fireEvent.click(within(overview).getByRole("button", { name: "Empty desk" }));
    await waitFor(() => expect(calls).toContainEqual({
      cmd: "live_workspace_request", payload: { request: { kind: "manage", action: { switch: "Empty desk" } } },
    }));
    expect(overview).not.toBeInTheDocument();
  });

  it("waits for pushed detail and ignores older snapshots", async () => {
    const { push } = mockOverview("rail-left");
    await screen.findByRole("main");
    await act(() => push({ ...openPanel, overview: null }));
    expect(screen.getByRole("status")).toHaveTextContent("Loading Workspaces");
    await act(() => push(openPanel));
    expect(screen.getByRole("button", { name: longName })).toHaveFocus();
    await act(() => emit(BAR_STATE_EVENT, { ...displayState(12), panel: null }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await act(() => push({ ...openPanel, overview: { displays: [] } }));
    expect(screen.getByText("No Workspaces")).toBeInTheDocument();
  });
});

const frontAppPanel: BarPanel = {
  id: "frontApp",
  session: 4,
  width: 340,
  height: 520,
  inset: 0,
  lastStart: 100,
  overview: null,
};
const notes = { pid: 42, name: "Notes", bundleId: "com.apple.Notes", icon: "data:image/png;base64,AAAA" };

describe("front app panel", () => {
  beforeEach(() => mockWindows("bar-local"));

  const detail = {
    accessible: true,
    windows: [
      { id: 7, title: "Groceries", workspace: "Home", minimized: false },
      { id: 8, title: "Plans", workspace: "Code", minimized: false },
    ],
    others: [{ bundleId: "com.apple.Safari", name: "Safari", windows: 2, icon: null }],
  };

  function mockFront(state: BarState) {
    let revision = state.revision;
    const push = (panel: BarPanel | null) => emit(BAR_STATE_EVENT, { ...state, revision: ++revision, panel });
    const calls = mockCommands({
      bar_state: () => state,
      bar_panel_open: async () => { await push(frontAppPanel); return null; },
      bar_panel_close: async () => { await push(null); return null; },
      menus: ({ request }) => request.kind === "frontApp" ? detail : request.kind === "menuBar" ? [] : null,
    });
    render(<BarWindow />);
    return calls;
  }

  const withApp = (state: BarState, narrow = false): BarState => ({
    ...state,
    frontApp: notes,
    display: { ...state.display, narrow },
  });

  it("shows the app's icon and name, and only the icon on a narrow display or a rail", async () => {
    mockFront(withApp(displayState(3)));
    const widget = await screen.findByRole("button", { name: "Notes, front app" });
    expect(widget).toHaveTextContent("Notes");
    expect(widget.querySelector("img")).toHaveAttribute("src", notes.icon);
    cleanup();
    mockFront(withApp(displayState(3), true));
    const narrow = await screen.findByRole("button", { name: "Notes, front app" });
    expect(narrow).not.toHaveTextContent("Notes");
    expect(narrow).toHaveAttribute("title", "Notes");
    cleanup();
    mockFront(withApp(displayState(3, false, "rail-right")));
    expect(await screen.findByRole("button", { name: "Notes, front app" })).not.toHaveTextContent("Notes");
  });

  it("is left out until an app is in front", async () => {
    mockFront(displayState(3));
    await screen.findByRole("main");
    expect(screen.queryByRole("button", { name: /front app/ })).not.toBeInTheDocument();
  });

  it("opens the panel for the Workspace showing on this display and names its pid", async () => {
    const calls = mockFront(withApp(displayState(5)));
    const trigger = await screen.findByRole("button", { name: "Notes, front app" });
    fireEvent.click(trigger);
    const panel = await screen.findByRole("dialog", { name: "Front app" });
    expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "frontApp" } });
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(within(panel).getByRole("menuitem", { name: /Hide Notes/ })).toHaveFocus();
    expect(await within(panel).findByRole("menuitem", { name: /Groceries/ })).toBeInTheDocument();
    expect(calls).toContainEqual({ cmd: "menus", payload: { request: { kind: "frontApp", pid: 42, workspace: "Code" } } });
    fireEvent.keyDown(document.body, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("closes the panel before it focuses a window in another Workspace", async () => {
    const calls = mockFront(withApp(displayState(3)));
    fireEvent.click(await screen.findByRole("button", { name: "Notes, front app" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: /Groceries/ }));
    await waitFor(() => expect(calls).toContainEqual({
      cmd: "menus",
      payload: { request: { kind: "focusWindow", pid: 42, window: 7, workspace: "Home" } },
    }));
    const commands = calls.map(({ cmd }) => cmd);
    expect(commands.indexOf("bar_panel_close")).toBeLessThan(commands.lastIndexOf("menus"));
  });

  it.each([
    ["Quit", { kind: "quitApp", pid: 42 }],
    ["Hide", { kind: "hideApp", pid: 42 }],
  ])("closes the panel, then asks to %s the app shown in the bar", async (name, request) => {
    const calls = mockFront(withApp(displayState(3)));
    fireEvent.click(await screen.findByRole("button", { name: "Notes, front app" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: new RegExp(`^${name} Notes`) }));
    await waitFor(() => expect(calls).toContainEqual({ cmd: "menus", payload: { request } }));
    const commands = calls.map(({ cmd }) => cmd);
    expect(commands.indexOf("bar_panel_close")).toBeLessThan(commands.lastIndexOf("menus"));
  });

  it("is a stop on the bar's keyboard path before the Workspaces", async () => {
    mockFront(withApp(displayState(3)));
    await screen.findByRole("main");
    await act(() => emit(BAR_FOCUS_EVENT));
    // With no current Workspace, the keyboard starts on the first stop, the front app.
    const front = screen.getByRole("button", { name: "Notes, front app" });
    await waitFor(() => expect(front).toHaveFocus());
    fireEvent.keyDown(front, { key: "ArrowRight" });
    expect(screen.getByRole("button", { name: "Workspace 1" })).toHaveFocus();
    fireEvent.keyDown(document.activeElement as Element, { key: "Tab", shiftKey: true });
    expect(front).toHaveFocus();
    fireEvent.keyDown(front, { key: "Enter" });
    expect(await screen.findByRole("dialog", { name: "Front app" })).toBeInTheDocument();
  });
});
