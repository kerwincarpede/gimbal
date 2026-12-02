import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

describe("FocusPage", () => {
  beforeEach(() => {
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
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "7" } });
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ width: 7, custom: expect.objectContaining({ width: 7 }) }));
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
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "8" } });
    fireEvent.click(await screen.findByRole("button", { name: "Save as preset" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Preset name" }), { target: { value: "bold corners" } });
    expect(screen.getByText("Replaces your preset of the same name.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Replace" }));
    await waitFor(() => expect(lastSaved(saved).presets).toEqual([expect.objectContaining({ name: "bold corners", width: 8 })]));
    fireEvent.click(screen.getByRole("button", { name: "Delete bold corners" }));
    await waitFor(() => expect(lastSaved(saved).presets).toEqual([]));
    // The look stays, now as Custom.
    expect(within(presets).getByRole("radio", { name: "Custom" })).toHaveAttribute("aria-checked", "true");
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
    start(undefined, { enabled: true, blend: 25, width: 12, opacity: 10, dimOthers: 30 });
    expect(screen.getByLabelText("Blend").style.getPropertyValue("--p")).toBe("25%");
    expect(screen.getByLabelText("Width").style.getPropertyValue("--p")).toBe("100%");
    expect(screen.getByLabelText("Opacity").style.getPropertyValue("--p")).toBe("0%");
    expect(screen.getByLabelText("Dim other windows").style.getPropertyValue("--p")).toBe("50%");
    expect(rangeFill(5, 5, 5)).toBe(0);
    expect(rangeFill(99, 0, 60)).toBe(100);
  });

  it("tunes every control, and the Frame preset goes back to the default", async () => {
    const { saved } = start(undefined, { enabled: true });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Style" })).getByRole("radio", { name: "Aura" }));
    await waitFor(() => expect(lastSaved(saved).mark).toBe("aura"));
    fireEvent.change(screen.getByRole("slider", { name: "Width" }), { target: { value: "7" } });
    await waitFor(() => expect(lastSaved(saved).width).toBe(7));
    fireEvent.change(screen.getByRole("slider", { name: "Opacity" }), { target: { value: "50" } });
    fireEvent.change(screen.getByRole("slider", { name: "Blend" }), { target: { value: "30" } });
    fireEvent.change(screen.getByRole("slider", { name: "Dim other windows" }), { target: { value: "20" } });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Placement" })).getByRole("radio", { name: "Inside" }));
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Motion" })).getByRole("radio", { name: "Jump" }));
    fireEvent.click(screen.getByRole("switch", { name: "Signals" }));
    fireEvent.click(screen.getByRole("switch", { name: "Hide in full screen" }));
    fireEvent.click(screen.getByRole("switch", { name: "Hide while moving" }));
    fireEvent.change(screen.getByRole("slider", { name: "Roundness" }), { target: { value: "4" } });
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Colour" })).getByRole("radio", { name: "Custom" }));
    fireEvent.change(screen.getByLabelText("Custom colour"), { target: { value: "#ff8800" } });
    const ignore = screen.getByRole("textbox", { name: "Skip these apps" });
    fireEvent.change(ignore, { target: { value: "Slack, zoom" } });
    fireEvent.blur(ignore);
    const look = { mark: "aura", width: 7, opacity: 50, blend: 30, dimOthers: 20, placement: "inside", motion: "jump", roundness: 4, color: "#ff8800" } as const;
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
    fireEvent.click(screen.getByRole("switch", { name: "Match the window's corners" }));
    await waitFor(() => expect(lastSaved(saved).roundness).toBe("auto"));
    expect(screen.getByText("Follows the window's own corners.")).toBeInTheDocument();
    fireEvent.click(within(screen.getByRole("radiogroup", { name: "Presets" })).getByRole("radio", { name: "Frame" }));
    await waitFor(() => expect(lastSaved(saved)).toMatchObject({ ...lookOf(DEFAULT_HIGHLIGHT), signals: false, ignore: ["Slack", "zoom"] }));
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
