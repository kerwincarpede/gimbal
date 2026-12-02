import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { HIGHLIGHT_STATE_EVENT } from "./api";
import { DEFAULT_HIGHLIGHT, type HighlightState } from "./highlight";
import HighlightWindow from "./HighlightWindow";

const RECT = { x: 100, y: 50, width: 400, height: 300 };

function state(changes: Partial<HighlightState> = {}): HighlightState {
  return { visible: true, rect: RECT, settings: { ...DEFAULT_HIGHLIGHT, enabled: true }, deskColor: null, signal: null, solid: false, dim: true, serial: 1, ...changes };
}

function start(initial: HighlightState) {
  const calls = mockCommands({
    runtime_request: () => "macos",
    highlight_request: ({ request }) => {
      if (request.kind !== "state") throw new Error(`Unexpected ${request.kind}`);
      return initial;
    },
  });
  render(<HighlightWindow />);
  return calls;
}

const mark = () => screen.queryByTestId("highlight-mark");

describe("HighlightWindow", () => {
  it("asks for the state on start and frames the focused window outside its edge", async () => {
    const calls = start(state());
    await waitFor(() => expect(mark()).not.toBeNull());
    expect(calls.some((call) => call.cmd === "highlight_request")).toBe(true);
    expect(document.documentElement).toHaveClass("highlight-window");
    expect(mark()).toHaveClass("hl-frame", "hl-jump");
    expect(mark()).toHaveStyle({ left: "98px", top: "48px", width: "404px", height: "304px" });
    expect(mark()?.style.getPropertyValue("--hl-color")).toBe("var(--accent)");
  });

  it("follows each change: amber for a leader, dashed when paused, hidden with nothing focused", async () => {
    start(state());
    await waitFor(() => expect(mark()).not.toBeNull());
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ signal: "leader", serial: 2 })));
    await waitFor(() => expect(mark()?.style.getPropertyValue("--hl-color")).toBe("var(--signal)"));
    expect(mark()).toHaveClass("hl-leader");
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ signal: "paused" })));
    await waitFor(() => expect(mark()).toHaveClass("hl-paused"));
    // A drag keeps the mark on the window, without the glide's lag.
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ moving: true, rect: { x: 300, y: 50, width: 400, height: 300 } })));
    await waitFor(() => expect(mark()).toHaveClass("hl-moving"));
    expect(mark()).toHaveStyle({ left: "298px" });
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ moving: false })));
    await waitFor(() => expect(mark()).not.toHaveClass("hl-moving"));
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ visible: false })));
    await waitFor(() => expect(mark()).toBeNull());
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ rect: null })));
    expect(mark()).toBeNull();
  });

  it("fills its own window on macOS, and a display overlay there only dims", async () => {
    start(state({ fill: 64, rect: null, dim: false }));
    await waitFor(() => expect(mark()).not.toBeNull());
    // Outside by its 2 px width, 64 px in from each edge of the window.
    expect(mark()).toHaveStyle({ left: "62px", top: "62px", right: "62px", bottom: "62px" });
    expect(mark()).toHaveClass("hl-moving");
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ mark: false, settings: { ...DEFAULT_HIGHLIGHT, enabled: true, dimOthers: 30 } })));
    await waitFor(() => expect(mark()).toBeNull());
    expect(screen.getByTestId("highlight-dim")).toBeInTheDocument();
  });

  it("keeps only the states sent to its own window", async () => {
    window.history.replaceState(null, "", "/?window=highlight&label=highlight-0");
    try {
      start(state());
      await waitFor(() => expect(mark()).not.toBeNull());
      await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ label: "highlight-mark", fill: 64 })));
      expect(mark()).toHaveStyle({ left: "98px" });
      await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ label: "highlight-0", visible: false })));
      await waitFor(() => expect(mark()).toBeNull());
    } finally {
      window.history.replaceState(null, "", "/");
    }
  });

  it("draws corners in the desk's colour, solid without a compositor", async () => {
    start(state({ settings: { ...DEFAULT_HIGHLIGHT, enabled: true, mark: "corners", color: "desk", placement: "inside" }, deskColor: "var(--c2)", solid: true }));
    await waitFor(() => expect(mark()).not.toBeNull());
    expect(mark()).toHaveClass("hl-corners", "hl-solid");
    expect(mark()).toHaveStyle({ left: "100px", top: "50px" });
    expect(mark()?.style.getPropertyValue("--hl-color")).toBe("var(--c2)");
    expect(mark()?.style.getPropertyValue("--hl-o")).toBe("1");
    expect(mark()?.querySelectorAll(".hl-c")).toHaveLength(4);
  });

  it("draws nothing while the highlight is off or the mark is None", async () => {
    start(state({ settings: { ...DEFAULT_HIGHLIGHT, enabled: false } }));
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ settings: { ...DEFAULT_HIGHLIGHT, enabled: true, mark: "none" } })));
    expect(mark()).toBeNull();
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ settings: { ...DEFAULT_HIGHLIGHT, enabled: true, mark: "none", dimOthers: 30 } })));
    await waitFor(() => expect(screen.getByTestId("highlight-dim")).toHaveStyle({ left: "100px", top: "50px" }));
    expect(mark()).toBeNull();
  });

  it("dims the whole display and draws no mark when the focused window is on another display", async () => {
    const spotlight = { ...DEFAULT_HIGHLIGHT, enabled: true, dimOthers: 45 };
    start(state({ settings: spotlight, rect: null }));
    await waitFor(() => expect(screen.getByTestId("highlight-dim")).toHaveClass("hl-dim-all"));
    expect(mark()).toBeNull();
    expect(screen.getByTestId("highlight-dim").style.getPropertyValue("--hl-dim")).toBe("0.45");
  });

  it("replays Flash on each focus change", async () => {
    const flash = { ...DEFAULT_HIGHLIGHT, enabled: true, motion: "flash" as const };
    start(state({ settings: flash, serial: 1 }));
    await waitFor(() => expect(mark()).toHaveClass("hl-flash"));
    const first = mark();
    await act(() => emit(HIGHLIGHT_STATE_EVENT, state({ settings: flash, serial: 2 })));
    await waitFor(() => expect(mark()).not.toBe(first));
  });
});
