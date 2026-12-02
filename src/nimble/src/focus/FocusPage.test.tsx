import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { HostContext } from "../app/platform";
import { ToastProvider } from "../app/toasts";
import type { RuntimeRequest } from "../runtime/api";
import { resetSettings } from "../runtime/settingStore";
import { mockCommands } from "../test/mockCommands";
import FocusPage from "./FocusPage";
import { DEFAULT_HIGHLIGHT, lookOf, rangeFill, type HighlightSupport } from "./highlight";

function start(support: HighlightSupport = { backend: "macos", compositor: null, composited: true }, initial: unknown = undefined, saveFails = false) {
  resetSettings(initial === undefined ? {} : { highlight: initial });
  const calls = mockCommands({
    highlight_request: ({ request }) => {
      if (request.kind !== "support") throw new Error(`Unexpected ${request.kind}`);
      return support;
    },
    runtime_request: ({ request }) => {
      if (request.kind === "setSetting") {
        if (saveFails) throw new Error("settings.toml has a mistake");
        return { revision: "r2" };
      }
      throw new Error(`Unexpected ${request.kind}`);
    },
  });
  render(
    <HostContext.Provider value={{ platform: support.backend === "windows" ? "windows" : support.backend === "macos" ? "macos" : "linux", wayland: support.backend === "wayland" }}>
      <ToastProvider>
        <FocusPage />
      </ToastProvider>
    </HostContext.Provider>,
  );
  const saved = () => calls
    .filter((call) => call.cmd === "runtime_request")
    .map((call) => (call.payload as { request: RuntimeRequest }).request)
    .filter((request): request is Extract<RuntimeRequest, { kind: "setSetting" }> => request.kind === "setSetting");
  return { calls, saved };
}

const lastSaved = (saved: () => { value: unknown }[]) => { const all = saved(); return all[all.length - 1]?.value as typeof DEFAULT_HIGHLIGHT; };

/** Opens one of Focus's tabs, and with Customise, one of its parts. */
function show(tab: "Presets" | "Customise" | "When it shows", part?: "Shape" | "Colour" | "Effects") {
  fireEvent.click(screen.getByRole("tab", { name: tab }));
  if (part) fireEvent.click(screen.getByRole("button", { name: new RegExp(`^${part}`) }));
}

describe("FocusPage", () => {
  beforeEach(() => {
    localStorage.clear();
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: vi.fn(() => Promise.resolve()) } });
  });

  it("starts off with Frame chosen and turns on from the switch", async () => {
    const { saved } = start();
    expect(screen.getByRole("heading", { name: "Focus" })).toBeInTheDocument();
    const on = screen.getByRole("switch", { name: "Highlight the focused window" });
    expect(on).toHaveAttribute("aria-checked", "false");
    expect(within(screen.getByRole("radiogroup", { name: "Presets" })).getByRole("radio", { name: "Frame" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Default")).toBeInTheDocument();
    expect(within(screen.getByRole("radiogroup", { name: "Presets" })).queryByRole("radio", { name: "Custom" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Save as preset" })).toBeNull();
    fireEvent.click(on);
    await waitFor(() => expect(lastSaved(saved)).toEqual({ ...DEFAULT_HIGHLIGHT, enabled: true }));
    expect(on).toHaveAttribute("aria-checked", "true");
    expect(screen.getByTestId("focus-preview")).toBeInTheDocument();
  });

  it("applies a preset card and shows it in the preview", async () => {
    const { saved } = start(undefined, { enabled: true });
    const presets = screen.getByRole("radiogroup", { name: "Presets" });
    expect(within(presets).getAllByRole("radio").map((card) => card.getAttribute("aria-label"))).toEqual(["Frame", "Aura", "Spotlight", "Corners", "Tag", "Flash"]);
    fireEvent.click(within(presets).getByRole("radio", { name: "Spotlight" }));
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ enabled: true, mark: "frame", width: 1, opacity: 60, dimOthers: 45 }));
    expect(within(presets).getByRole("radio", { name: "Spotlight" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Spotlight", { selector: "b" })).toBeInTheDocument();
    expect(within(screen.getByTestId("focus-preview")).getByTestId("highlight-dim")).toBeInTheDocument();
  });

  it("keeps your changes as Custom while you try presets, and goes back to them", async () => {
    const { saved } = start(undefined, { enabled: true });
    show("Customise", "Shape");
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "7" } });
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ width: 7, custom: expect.objectContaining({ width: 7 }) }));
    show("Presets");
    const presets = screen.getByRole("radiogroup", { name: "Presets" });
    expect(within(presets).getByRole("radio", { name: "Custom" })).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Custom", { selector: "b" })).toBeInTheDocument();
    fireEvent.click(within(presets).getByRole("radio", { name: "Aura" }));
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ mark: "aura", width: 4 }));
    // Custom is still there, holding the width you chose.
    fireEvent.click(within(presets).getByRole("radio", { name: "Custom" }));
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ mark: "frame", width: 7 }));
    expect(within(presets).getByRole("radio", { name: "Custom" })).toHaveAttribute("aria-checked", "true");
  });

  it("saves your look as a preset of your own, and deletes it", async () => {
    const { saved } = start(undefined, { enabled: true, mark: "corners", width: 6 });
    fireEvent.click(screen.getByRole("button", { name: "Save as preset" }));
    const name = screen.getByRole("textbox", { name: "Preset name" });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Give the preset a name.");
    fireEvent.change(name, { target: { value: "Frame" } });
    expect(screen.getByRole("alert")).toHaveTextContent(/built-in/);
    fireEvent.change(name, { target: { value: "Bold corners" } });
    fireEvent.submit(name);
    await waitFor(() => expect(lastSaved(saved).presets).toEqual([{ name: "Bold corners", ...lookOf({ ...DEFAULT_HIGHLIGHT, mark: "corners", width: 6 }) }]));
    expect(await screen.findByText("Saved Bold corners")).toBeInTheDocument();
    const presets = screen.getByRole("radiogroup", { name: "Presets" });
    expect(within(presets).getByRole("radio", { name: "Bold corners" })).toHaveAttribute("aria-checked", "true");
    expect(within(presets).queryByRole("radio", { name: "Custom" })).toBeNull();
    // Saving again under the same name replaces it.
    show("Customise");
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "8" } });
    fireEvent.click(await screen.findByRole("button", { name: "Save as preset" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Preset name" }), { target: { value: "bold corners" } });
    expect(screen.getByText("Replaces your preset of the same name.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Replace" }));
    await waitFor(() => expect(lastSaved(saved).presets).toEqual([expect.objectContaining({ name: "bold corners", width: 8 })]));
    show("Presets");
    fireEvent.click(screen.getByRole("button", { name: "Delete bold corners" }));
    await waitFor(() => expect(lastSaved(saved).presets).toEqual([]));
    // The look stays, now as Custom.
    expect(within(screen.getByRole("radiogroup", { name: "Presets" })).getByRole("radio", { name: "Custom" })).toHaveAttribute("aria-checked", "true");
  });

  it("closes the name field on Cancel or Escape", () => {
    start(undefined, { enabled: true, width: 9 });
    fireEvent.click(screen.getByRole("button", { name: "Save as preset" }));
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("textbox", { name: "Preset name" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Save as preset" }));
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Preset name" }), { key: "Escape" });
    expect(screen.queryByRole("textbox", { name: "Preset name" })).toBeNull();
  });

  it("draws the preview's mark above the window, so an inside mark stays visible", () => {
    start(undefined, { enabled: true, placement: "inside", dimOthers: 30 });
    const preview = screen.getByTestId("focus-preview");
    const mark = within(preview).getByTestId("highlight-mark");
    const windows = preview.querySelectorAll(".focus-window");
    const focused = windows[windows.length - 1];
    expect(focused.compareDocumentPosition(mark) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // The window sits inside its mark, as on screen.
    expect(within(preview).getByTestId("focus-window")).toHaveStyle({ left: "70px", top: "58px", width: "270px", height: "160px" });
    expect(mark).toHaveStyle({ left: "70px", top: "58px" });
    const dim = within(preview).getByTestId("highlight-dim");
    expect(dim.compareDocumentPosition(focused) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("fills each slider's track up to its value", () => {
    start(undefined, { enabled: true, blend: 25, width: 12, opacity: 10, dimOthers: 60 });
    show("Customise", "Shape");
    expect(screen.getByLabelText("Width").style.getPropertyValue("--p")).toBe("100%");
    show("Customise", "Colour");
    expect(screen.getByLabelText("Blend").style.getPropertyValue("--p")).toBe("25%");
    expect(screen.getByLabelText("Opacity").style.getPropertyValue("--p")).toBe("0%");
    show("Customise", "Effects");
    expect(screen.getByLabelText("Dim other windows").style.getPropertyValue("--p")).toBe("100%");
    expect(rangeFill(5, 5, 5)).toBe(0);
    expect(rangeFill(99, 0, 60)).toBe(100);
  });

  it("tunes every control, and the Frame preset goes back to the default", async () => {
    const { saved } = start(undefined, { enabled: true });
    show("Customise", "Shape");
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Style" })).getByRole("radio", { name: "Aura" }));
    await waitFor(() => expect(lastSaved(saved).mark).toBe("aura"));
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "7" } });
    await waitFor(() => expect(lastSaved(saved).width).toBe(7));
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Placement" })).getByRole("radio", { name: "Inside" }));
    fireEvent.change(screen.getByRole("slider", { name: "Roundness" }), { target: { value: "4" } });
    // Aura glows rather than fading out, so it has no blend: Frame has.
    show("Customise", "Colour");
    expect(screen.queryByRole("slider", { name: "Blend" })).toBeNull();
    fireEvent.change(screen.getByRole("slider", { name: "Opacity" }), { target: { value: "50" } });
    expect(screen.queryByLabelText("Custom colour")).toBeNull();
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Colour" })).getByRole("radio", { name: "Custom" }));
    fireEvent.change(screen.getByLabelText("Custom colour"), { target: { value: "#ff8800" } });
    show("Customise", "Effects");
    expect(screen.queryByRole("slider", { name: "Dim other windows" })).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Dim others" }));
    await waitFor(() => expect(lastSaved(saved).dimOthers).toBe(30));
    fireEvent.change(screen.getByRole("slider", { name: "Dim other windows" }), { target: { value: "20" } });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Motion" })).getByRole("radio", { name: "Glide" }));
    show("When it shows");
    fireEvent.click(screen.getByRole("switch", { name: "Signals" }));
    fireEvent.click(screen.getByRole("switch", { name: "Hide in full screen" }));
    fireEvent.click(screen.getByRole("switch", { name: "Hide while moving" }));
    const ignore = screen.getByRole("textbox", { name: "Skip these apps" });
    fireEvent.change(ignore, { target: { value: "Slack, zoom" } });
    fireEvent.blur(ignore);
    const look = { mark: "aura", width: 7, opacity: 50, blend: 0, dimOthers: 20, placement: "inside", motion: "glide", roundness: 4, color: "#ff8800" } as const;
    await waitFor(() => expect(lastSaved(saved)).toEqual({
      ...DEFAULT_HIGHLIGHT,
      enabled: true,
      ...look,
      signals: false,
      hideInFullScreen: false,
      hideWhileMoving: true,
      ignore: ["Slack", "zoom"],
      custom: { ...lookOf(DEFAULT_HIGHLIGHT), ...look },
    }));
    expect(screen.getByText("Custom", { selector: "b" })).toBeInTheDocument();
    show("Customise", "Shape");
    fireEvent.click(screen.getByRole("switch", { name: "Match the window's corners" }));
    await waitFor(() => expect(lastSaved(saved).roundness).toBe("auto"));
    expect(screen.queryByRole("slider", { name: "Roundness" })).toBeNull();
    fireEvent.click(screen.getByRole("switch", { name: "Match the window's corners" }));
    await waitFor(() => expect(lastSaved(saved).roundness).toBe(16));
    show("Customise", "Effects");
    fireEvent.click(screen.getByRole("switch", { name: "Dim others" }));
    await waitFor(() => expect(lastSaved(saved).dimOthers).toBe(0));
    show("Presets");
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Presets" })).getByRole("radio", { name: "Frame" }));
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ ...lookOf(DEFAULT_HIGHLIGHT), signals: false, ignore: ["Slack", "zoom"] }));
  });

  it("leads with presets and keeps the other settings a tab away", () => {
    start(undefined, { enabled: true });
    expect(screen.getByRole("tab", { name: "Presets" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tabpanel", { name: "Presets" })).toBeInTheDocument();
    expect(screen.getByText("A thin line around the window.")).toBeInTheDocument();
    expect(screen.queryByRole("slider")).toBeNull();
    expect(screen.queryByRole("switch", { name: "Signals" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Customise" }));
    expect(screen.getByRole("tab", { name: "Customise" })).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("radiogroup", { name: "Presets" })).toBeNull();
  });

  it("opens one part of Customise at a time and sums up the others", () => {
    start(undefined, { enabled: true, dimOthers: 45, width: 3 });
    show("Customise");
    const shape = screen.getByRole("button", { name: /^Shape/ });
    expect(shape).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("region", { name: "Shape" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Colour/ })).toHaveTextContent("Accent · 100%");
    expect(screen.getByRole("button", { name: /^Effects/ })).toHaveTextContent("Dims others 45% · Jump");
    show("Customise", "Colour");
    expect(shape).toHaveAttribute("aria-expanded", "false");
    expect(shape).toHaveTextContent("Frame · 3 px · Outside");
    expect(screen.queryByRole("slider", { name: "Width" })).toBeNull();
    expect(screen.getByRole("slider", { name: "Opacity" })).toBeInTheDocument();
  });

  it("explains the desk colour only when it is chosen", () => {
    start(undefined, { enabled: true, color: "desk" });
    show("Customise", "Colour");
    expect(screen.getByText(/Uses the Workspace colour/)).toBeInTheDocument();
  });

  it("shows only dimming when there is no mark", () => {
    start(undefined, { enabled: true, mark: "none", dimOthers: 40 });
    localStorage.setItem("nimble.focus.part", "colour");
    show("Customise");
    // Colour has nothing to colour, so Effects is open instead.
    expect(screen.queryByRole("button", { name: /^Colour/ })).toBeNull();
    expect(screen.getByRole("button", { name: /^Effects/ })).toHaveAttribute("aria-expanded", "false");
    show("Customise", "Shape");
    expect(screen.getByRole("radiogroup", { name: "Style" })).toBeInTheDocument();
    expect(screen.queryByRole("slider", { name: "Width" })).toBeNull();
    expect(screen.queryByRole("radiogroup", { name: "Placement" })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Match the window's corners" })).toBeNull();
    expect(screen.getByText(/only dimming under Effects/)).toBeInTheDocument();
    show("Customise", "Effects");
    expect(screen.getByRole("slider", { name: "Dim other windows" })).toBeInTheDocument();
    expect(screen.queryByRole("radiogroup", { name: "Motion" })).toBeNull();
  });

  it("remembers the tab and the part of Customise last open", () => {
    start(undefined, { enabled: true });
    show("Customise", "Effects");
    expect(localStorage.getItem("nimble.focus.tab")).toBe("customise");
    expect(localStorage.getItem("nimble.focus.part")).toBe("effects");
    cleanup();
    start(undefined, { enabled: true });
    expect(screen.getByRole("tab", { name: "Customise" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("button", { name: /^Effects/ })).toHaveAttribute("aria-expanded", "true");
    show("When it shows");
    cleanup();
    start(undefined, { enabled: true });
    expect(screen.getByRole("tab", { name: "When it shows" })).toHaveAttribute("aria-selected", "true");
  });

  it("starts on Presets when what it remembers is not a tab", () => {
    localStorage.setItem("nimble.focus.tab", "elsewhere");
    start(undefined, { enabled: true });
    expect(screen.getByRole("tab", { name: "Presets" })).toHaveAttribute("aria-selected", "true");
  });

  it("scales the preview's windows to its size once measured", () => {
    const callbacks: (() => void)[] = [];
    const resize = () => callbacks.forEach((callback) => callback());
    vi.stubGlobal("ResizeObserver", class {
      constructor(callback: () => void) {
        callbacks.push(callback);
      }
      observe() {}
      disconnect() {}
    });
    const width = vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(0);
    const height = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(0);
    try {
      start(undefined, { enabled: true });
      // Nothing is drawn before the preview has a size.
      expect(screen.queryByTestId("focus-window")).toBeNull();
      width.mockReturnValue(223);
      height.mockReturnValue(130);
      act(() => resize());
      expect(screen.getByTestId("focus-window")).toHaveStyle({ left: "35px", top: "29px", width: "135px", height: "80px" });
      // The same size again changes nothing.
      act(() => resize());
      expect(screen.getByTestId("focus-window")).toHaveStyle({ width: "135px" });
    } finally {
      vi.unstubAllGlobals();
      width.mockRestore();
      height.mockRestore();
    }
  });

  it("goes back and says why when a save fails", async () => {
    start(undefined, undefined, true);
    const on = screen.getByRole("switch", { name: "Highlight the focused window" });
    fireEvent.click(on);
    expect(await screen.findByText(/Couldn't save/)).toBeInTheDocument();
    expect(on).toHaveAttribute("aria-checked", "false");
  });

  it("offers the running Wayland compositor's snippet to copy", async () => {
    start({ backend: "wayland", compositor: "hyprland", composited: true });
    const snippet = await screen.findByRole("region", { name: "Hyprland snippet" });
    expect(within(snippet).getByText(/col\.active_border/)).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Highlight the focused window" })).toBeDisabled();
    await act(async () => {
      fireEvent.click(within(snippet).getByRole("button", { name: "Copy" }));
    });
    expect(navigator.clipboard.writeText).toHaveBeenCalledWith(expect.stringContaining("border_size = 2"));
  });

  it("explains where nothing can be drawn", async () => {
    start({ backend: "wayland", compositor: "other", composited: true });
    expect(await screen.findByText(/Wayland doesn't let apps draw over other windows/)).toBeInTheDocument();
  });

  it("notes a system where the highlight is unsupported", async () => {
    start({ backend: "none", compositor: null, composited: false });
    expect(await screen.findByText("The focus highlight isn't available on this system.")).toBeInTheDocument();
  });

  it("notes that X11 without a compositor draws solid", async () => {
    start({ backend: "x11", compositor: null, composited: false });
    expect(await screen.findByText(/drawn solid/)).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Highlight the focused window" })).not.toBeDisabled();
  });
});
