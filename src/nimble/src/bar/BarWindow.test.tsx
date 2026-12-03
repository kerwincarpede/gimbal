import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import BarWindow from "./BarWindow";
import { BAR_FOCUS_EVENT, BAR_RESIGNED_EVENT, BAR_STATE_EVENT, type BarLayout, type BarState, type BarWidgetSetting } from "./api";

function displayState(
  count: number,
  notched = true,
  layout: BarLayout = notched ? "wings" : "full",
  widgets: BarWidgetSetting[] = [],
): BarState {
  return {
    revision: 1,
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
      bar_open_workspaces: () => null,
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
      expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_open_workspaces" }));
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
    fireEvent.keyDown(document.activeElement as Element, { key: "Tab", shiftKey: true });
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

  it("activates with Space, reaches +N with End and opens Workspaces, and leaves on blur", async () => {
    const calls = mockCommands({
      bar_state: () => displayState(12),
      bar_release: () => null,
      bar_open_workspaces: () => null,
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
    await waitFor(() => expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_open_workspaces" })));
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
