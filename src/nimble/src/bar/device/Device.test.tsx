import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { BAR_FOCUS_EVENT, BAR_STATE_EVENT, type BarLayout, type BarPanel, type BarPanelId, type BarState } from "../api";
import BarWindow from "../BarWindow";
import * as workspaceButtons from "../WorkspaceButtons";
import { deviceReadingEvent, type DeviceAudio, type DeviceReading } from "./api";
import { batteryStatus, clockDate, currentWeek, isoWeek, monthCalendar } from "./format";

const minuteMs = Date.UTC(2026, 11, 3, 10, 42);
const audio = { outputId: 12, name: "MacBook Pro Speakers", volume: 45, volumeSettable: true, muted: false, muteSettable: true };
const reading = { revision: 1, clock: { time: "10:42", minuteMs, offsetSeconds: 0, firstWeekday: 1 }, battery: { percent: 82, power: { kind: "discharging", minutes: 370 } }, audio, displayAwake: null } satisfies DeviceReading;
const panel: BarPanel = { id: "volume", session: 2, width: 340, height: 280, inset: 0, lastStart: 800, overview: null };
const panelFor = (id: BarPanelId): BarPanel => ({ ...panel, id });
const state = (layout: BarLayout, narrow = false): BarState => ({
  display: { id: "local", layout, notchWidth: layout === "capsules" ? 160 : 0, notchHeight: layout === "capsules" ? 32 : 0, notchOffset: 0, narrow, widgets: [] },
  frontApp: null,
  panel: null,
  revision: 1,
  workspaces: { managing: true, rows: [{ name: "Code", displayId: "local", focused: true, showing: true, windows: 1 }] },
});

const audioSample = (revision: number, changes: Partial<DeviceAudio>): DeviceReading => ({
  ...reading, revision, audio: { ...audio, ...changes },
});

function pendingWrite() {
  let resolve!: (sample: DeviceReading) => void;
  const promise = new Promise<DeviceReading>((done) => { resolve = done; });
  return { promise, resolve };
}

beforeEach(() => mockWindows("bar-local"));

it.each([
  { layout: "capsules", slot: ".bar-trailing", name: /^Clock:/, id: "clock", title: "Clock" },
  { layout: "full", slot: ".bar-trailing", name: /^Volume:/, id: "volume", title: "Sound" },
  { layout: "rail-left", slot: ".bar-rail-bottom", name: /^Battery:/, id: "battery", title: "Battery" },
  { layout: "rail-right", slot: ".bar-rail-bottom", name: /^Clock:/, id: "clock", title: "Clock" },
] as const)("opens the $title panel from its reading in the $layout layout", async ({ layout, slot, name, id, title }) => {
  const initial = state(layout);
  const calls = mockCommands({
    bar_state: () => initial,
    bar_panel_open: () => null,
    bar_panel_close: () => null,
    device_reading: () => reading,
  });
  render(<BarWindow />);
  const trigger = await screen.findByRole("button", { name });
  expect(trigger.closest(slot)).toContainElement(screen.getByRole("button", { name: /^Battery:/ }));
  expect(trigger.closest(slot)).toContainElement(screen.getByRole("button", { name: /^Volume:/ }));
  expect(trigger.closest(slot)).toContainElement(screen.getByRole("button", { name: /^Clock:/ }));
  fireEvent.click(trigger);
  expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id } });
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2, panel: panelFor(id) }));
  const dialog = screen.getByRole("dialog", { name: title });
  expect(within(dialog).getByRole("heading", { name: title })).toBeVisible();
  if (id === "clock") {
    const calendar = within(dialog).getByRole("region", { name: "Calendar" });
    expect(within(calendar).getByRole("heading")).toHaveTextContent(monthCalendar(reading.clock).title);
    expect(within(calendar).getAllByRole("rowheader").map((week) => week.textContent)).toEqual(["49", "50", "51", "52", "53", "1"]);
    expect(within(calendar).getByRole("cell", { current: "date" })).toHaveTextContent("3");
    expect(dialog).not.toHaveTextContent("Output");
  } else if (id === "volume") {
    expect(within(dialog).getByRole("heading", { name: "Sound" }).parentElement).toHaveTextContent("SoundMacBook Pro Speakers");
    expect(within(dialog).getByRole("slider", { name: "Volume" })).toHaveFocus();
    expect(within(dialog).queryByRole("region", { name: "Battery" })).not.toBeInTheDocument();
  } else {
    expect(dialog).toHaveTextContent("about 6 h 10 min left");
    expect(within(dialog).queryByRole("slider")).not.toBeInTheDocument();
  }
  expect(trigger).toHaveAttribute("aria-expanded", "true");
  for (const other of [/^Battery:/, /^Volume:/, /^Clock:/].filter((other) => !other.test(trigger.getAttribute("aria-label") ?? ""))) {
    expect(screen.getByRole("button", { name: other })).toHaveAttribute("aria-expanded", "false");
  }
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_panel_close" }));
});

it.each(["capsules", "full", "rail-left", "rail-right"] as const)("shows a stop-only cup before the battery in the %s layout", async (layout) => {
  const calls = mockCommands({
    bar_state: () => state(layout),
    device_reading: () => reading,
    set_display_awake: () => null,
  });
  render(<BarWindow />);
  const battery = await screen.findByRole("button", { name: /^Battery:/ });
  expect(screen.queryByRole("button", { name: "Let the display sleep" })).not.toBeInTheDocument();

  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, displayAwake: { sinceMs: minuteMs, stopChord: null } }));
  const cup = screen.getByRole("button", { name: "Let the display sleep" });
  expect(battery.previousElementSibling).toBe(cup);
  fireEvent.click(cup);
  expect(calls).toContainEqual({ cmd: "set_display_awake", payload: { enabled: false } });
  expect(calls.some(({ cmd }) => cmd === "bar_panel_open")).toBe(false);
  expect(cup).toBeInTheDocument();

  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 3 }));
  expect(cup).not.toBeInTheDocument();
});

it("reaches the cup by keyboard without changing Workspace arrow navigation", async () => {
  const calls = mockCommands({
    bar_state: () => state("full"),
    bar_release: () => null,
    device_reading: () => ({ ...reading, displayAwake: { sinceMs: minuteMs, stopChord: null } }),
    set_display_awake: () => null,
  });
  render(<BarWindow />);
  const cup = await screen.findByRole("button", { name: "Let the display sleep" });
  const current = screen.getByRole("button", { name: "Workspace Code" });
  await act(() => emit(BAR_FOCUS_EVENT));
  expect(current).toHaveFocus();
  fireEvent.keyDown(current, { key: "ArrowRight" });
  expect(current).toHaveFocus();
  for (const name of ["CPU unavailable", "Memory unavailable", "Let the display sleep", /^Battery:/]) {
    fireEvent.keyDown(document.activeElement as Element, { key: "Tab" });
    expect(screen.getByRole("button", { name })).toHaveFocus();
  }
  cup.focus();
  fireEvent.keyDown(cup, { key: "Enter" });
  expect(calls).toContainEqual({ cmd: "set_display_awake", payload: { enabled: false } });
  expect(calls.some(({ cmd }) => cmd === "bar_release")).toBe(true);
});

it.each(["no battery", "battery widget off"] as const)("still shows the cup with %s", async (condition) => {
  const initial = state("full");
  if (condition === "battery widget off") initial.display.widgets = [{ id: "battery", enabled: false }];
  mockCommands({
    bar_state: () => initial,
    device_reading: () => ({
      ...reading, battery: condition === "no battery" ? null : reading.battery,
      displayAwake: { sinceMs: minuteMs, stopChord: null },
    }),
  });
  render(<BarWindow />);
  const cup = await screen.findByRole("button", { name: "Let the display sleep" });
  expect(cup).toBeVisible();
  expect(cup.nextElementSibling).toBe(screen.getByRole("button", { name: /^Volume:/ }));
  expect(screen.queryByRole("button", { name: /^Battery:/ })).not.toBeInTheDocument();
});

it("ends the right group with the cup when every Device widget is off", async () => {
  const initial = state("full");
  initial.display.widgets = ["clock", "battery", "volume"].map((id) => ({ id, enabled: false }));
  const calls = mockCommands({
    bar_state: () => initial,
    device_reading: () => ({ ...reading, displayAwake: { sinceMs: minuteMs, stopChord: null } }),
    set_display_awake: () => null,
  });
  render(<BarWindow />);
  const cup = await screen.findByRole("button", { name: "Let the display sleep" });
  expect(screen.queryByRole("button", { name: /^(Clock|Battery|Volume):/ })).not.toBeInTheDocument();
  expect(cup.nextElementSibling).toBeNull();
  fireEvent.click(cup);
  expect(calls).toContainEqual({ cmd: "set_display_awake", payload: { enabled: false } });
});

it("shows elapsed time and the current stop key only while the display is kept awake", async () => {
  // global-hotkey writes shift first; the panel shows Nimble's order.
  const displayAwake = { sinceMs: minuteMs - 500, stopChord: "shift+alt+KeyC" };
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel: panelFor("battery") }),
    bar_panel_close: () => null,
    device_reading: () => ({ ...reading, displayAwake }),
    set_display_awake: () => null,
  });
  render(<BarWindow />);
  const dialog = await screen.findByRole("dialog", { name: "Battery" });
  const awake = (await within(dialog).findByText(/^Keeping the display awake/)).parentElement as HTMLElement;
  expect(awake).toHaveTextContent(/^Keeping the display awake for less than 1 min⌥⇧C stops$/);
  expect(within(awake).getByText("⌥⇧C")).toHaveClass("kc");

  const clock = { ...reading.clock, time: "11:47", minuteMs: minuteMs + 65 * 60_000 };
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, clock, displayAwake: { ...displayAwake, stopChord: null } }));
  const line = within(dialog).getByText(/^Keeping the display awake/);
  expect(line).toHaveTextContent(/^Keeping the display awake for 1 h 5 min$/);
  expect(awake).not.toHaveTextContent("stops");

  const cup = screen.getByRole("button", { name: "Let the display sleep" });
  fireEvent.pointerDown(cup);
  fireEvent.click(cup);
  expect(calls.some(({ cmd }) => cmd === "bar_panel_close")).toBe(false);
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 3, clock }));
  expect(dialog).toBeInTheDocument();
  expect(line).not.toBeInTheDocument();
});

it("moves the date to the panel on a narrow display and omits a missing battery", async () => {
  const initial = state("capsules", true);
  mockCommands({ bar_state: () => ({ ...initial, panel, workspaces: { managing: false, rows: [] } }), device_reading: () => ({ ...reading, battery: null, audio: { ...audio, volume: null, volumeSettable: false, muteSettable: false } }) });
  render(<BarWindow />);
  const clock = await screen.findByRole("button", { name: /^Clock:/ });
  expect(clock).toHaveTextContent(/^10:42$/);
  expect(screen.queryByText(clockDate(reading.clock))).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Battery:/ })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Volume unavailable" })).toBeInTheDocument();
  const dialog = screen.getByRole("dialog", { name: "Sound" });
  expect(within(dialog).queryByRole("region", { name: "Battery" })).not.toBeInTheDocument();
  expect(within(dialog).getByRole("slider", { name: "Volume" })).toBeDisabled();
  expect(within(dialog).getByRole("button", { name: "Mute" })).toBeDisabled();
});

it("shows the same pushed readings in the bar and panel even if an older reply arrives later", async () => {
  const volumeWrite = pendingWrite();
  const muteWrite = pendingWrite();
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: () => volumeWrite.promise,
    set_muted: () => muteWrite.promise,
  });
  const workspace = vi.spyOn(workspaceButtons, "WorkspaceButton");
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  const mute = screen.getByRole("button", { name: "Mute" });
  const clock = screen.getByRole("button", { name: /^Clock:/ });
  expect(clock).toHaveTextContent(clockDate(reading.clock));
  expect(slider).toHaveValue("45");
  workspace.mockClear();
  fireEvent.change(slider, { target: { value: "61" } });
  fireEvent.click(mute);
  expect(calls).toContainEqual({ cmd: "set_volume", payload: { outputId: 12, percent: 61 } });
  expect(calls).toContainEqual({ cmd: "set_muted", payload: { outputId: 12, muted: true } });
  // The panel's store subscription can land a render after the event.
  await waitFor(() => expect(slider).toHaveValue("61"));
  expect(screen.getByRole("button", { name: "Volume: 45%" })).toBeInTheDocument();
  const latest: DeviceReading = { ...audioSample(3, { volume: 61, muted: true }), battery: { percent: 83, power: { kind: "charging", minutes: 25 } } };
  await act(() => emit(deviceReadingEvent("bar-local"), latest));
  await act(async () => {
    volumeWrite.resolve(audioSample(2, { volume: 61 }));
    muteWrite.resolve(latest);
  });
  expect(screen.getByRole("button", { name: "Volume: 61%, muted" })).toBeInTheDocument();
  expect(slider).toHaveValue("61");
  expect(mute).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("button", { name: /Battery: 83%.*until full/ })).toBeInTheDocument();
  expect(calls.filter(({ cmd }) => cmd === "device_reading")).toHaveLength(1);
  expect(workspace).not.toHaveBeenCalled();
  workspace.mockRestore();
});

it("keeps newer device events if the initial reply arrives late and shows setter errors", async () => {
  let deliver: (sample: DeviceReading) => void = () => {};
  const initial = new Promise<DeviceReading>((resolve) => { deliver = resolve; });
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => initial,
    set_volume: () => { throw new Error("Could not change volume"); },
    set_muted: () => { throw new Error("Could not change mute"); },
  });
  render(<BarWindow />);
  await waitFor(() => expect(calls.some(({ cmd }) => cmd === "device_reading")).toBe(true));
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 3, audio: { ...audio, volume: 80 } }));
  await act(async () => { deliver(reading); await initial; });
  const slider = screen.getByRole("slider", { name: "Volume" });
  expect(slider).toHaveValue("80");
  fireEvent.change(slider, { target: { value: "49" } });
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not change volume");
  expect(slider).toHaveValue("80");
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("Could not change mute"));
});

it("sends the next slider edit as soon as a stepped output reports its actual value", async () => {
  const first = pendingWrite();
  const last = pendingWrite();
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: ({ percent }) => percent === 61 ? first.promise : last.promise,
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "61" } });
  fireEvent.change(slider, { target: { value: "73" } });
  await act(async () => first.resolve(audioSample(2, { volume: 60 })));
  expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
    { cmd: "set_volume", payload: { outputId: 12, percent: 61 } },
    { cmd: "set_volume", payload: { outputId: 12, percent: 73 } },
  ]);
  expect(screen.getByRole("button", { name: "Volume: 60%" })).toBeInTheDocument();
  expect(slider).toHaveValue("73");
  await act(async () => last.resolve(audioSample(3, { volume: 72 })));
  expect(screen.getByRole("button", { name: "Volume: 72%" })).toBeInTheDocument();
  expect(slider).toHaveValue("72");
  // A second request at 73 lands on the same 72 step and emits nothing.
  await act(async () => { fireEvent.change(slider, { target: { value: "73" } }); });
  expect(slider).toHaveValue("72");
});

it("never acknowledges a return to the old volume from a clock event or a timer", async () => {
  const first = pendingWrite();
  const last = pendingWrite();
  const raised = audioSample(3, { volume: 61 });
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: ({ percent }) => percent === 61 ? first.promise : last.promise,
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "61" } });
  fireEvent.change(slider, { target: { value: "45" } });
  vi.useFakeTimers();
  try {
    await act(() => vi.advanceTimersByTimeAsync(2500));
    expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
      { cmd: "set_volume", payload: { outputId: 12, percent: 61 } },
    ]);
    await act(async () => first.resolve(raised));
    expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
      { cmd: "set_volume", payload: { outputId: 12, percent: 61 } },
      { cmd: "set_volume", payload: { outputId: 12, percent: 45 } },
    ]);
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, clock: { ...reading.clock, time: "10:43", minuteMs: minuteMs + 60_000 } }));
    await act(() => emit(deviceReadingEvent("bar-local"), raised));
    expect(slider).toHaveValue("45");
    expect(screen.getByRole("button", { name: "Volume: 61%" })).toBeInTheDocument();
    await act(async () => last.resolve(audioSample(4, { volume: 45 })));
    await act(() => emit(deviceReadingEvent("bar-local"), raised));
    expect(slider).toHaveValue("45");
    expect(screen.getByRole("button", { name: "Volume: 45%" })).toBeInTheDocument();
    await act(() => emit(deviceReadingEvent("bar-local"), audioSample(5, { volume: 39 })));
    expect(slider).toHaveValue("39");
  } finally {
    vi.useRealTimers();
  }
});

it("reverses a pending mute on the second click without waiting for a pushed event", async () => {
  const first = pendingWrite();
  const last = pendingWrite();
  const muted = audioSample(2, { muted: true });
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_muted: ({ muted }) => muted ? first.promise : last.promise,
  });
  render(<BarWindow />);
  const button = await screen.findByRole("button", { name: "Mute" });
  fireEvent.click(button);
  await waitFor(() => expect(button).toHaveAttribute("aria-pressed", "true"));
  fireEvent.click(button);
  await waitFor(() => expect(button).toHaveAttribute("aria-pressed", "false"));
  await act(async () => first.resolve(muted));
  expect(button).toHaveAttribute("aria-pressed", "false");
  expect(calls.filter(({ cmd }) => cmd === "set_muted")).toEqual([
    { cmd: "set_muted", payload: { outputId: 12, muted: true } },
    { cmd: "set_muted", payload: { outputId: 12, muted: false } },
  ]);
  await act(async () => last.resolve(audioSample(3, { muted: false })));
  await act(() => emit(deviceReadingEvent("bar-local"), muted));
  expect(button).toHaveAttribute("aria-pressed", "false");
  expect(screen.getByRole("button", { name: "Volume: 45%" })).toBeInTheDocument();
});

it("matches the panel to the bar when the output ignores a mute write", async () => {
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_muted: () => reading,
  });
  render(<BarWindow />);
  const button = await screen.findByRole("button", { name: "Mute" });
  await act(async () => { fireEvent.click(button); });
  expect(calls).toContainEqual({ cmd: "set_muted", payload: { outputId: 12, muted: true } });
  expect(button).toHaveAttribute("aria-pressed", "false");
  expect(screen.getByRole("button", { name: "Volume: 45%" })).toBeInTheDocument();
  await act(() => emit(deviceReadingEvent("bar-local"), audioSample(2, { muted: true })));
  expect(button).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("button", { name: "Volume: 45%, muted" })).toBeInTheDocument();
});

it("still writes the final slider value when the panel closes mid-drag", async () => {
  const initial = state("full");
  const first = pendingWrite();
  const calls = mockCommands({
    bar_state: () => ({ ...initial, panel }),
    device_reading: () => reading,
    bar_panel_close: () => null,
    set_volume: ({ percent }) => percent === 68 ? first.promise : audioSample(3, { volume: percent }),
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "68" } });
  fireEvent.change(slider, { target: { value: "73" } });
  fireEvent.keyDown(slider, { key: "Escape" });
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2 }));
  expect(slider).not.toBeInTheDocument();
  await act(async () => first.resolve(audioSample(2, { volume: 68 })));
  expect(calls).toContainEqual({ cmd: "set_volume", payload: { outputId: 12, percent: 73 } });
  expect(screen.getByRole("button", { name: "Volume: 73%" })).toBeInTheDocument();
});

it("drops a queued slider change when the default output changes", async () => {
  const pending = pendingWrite();
  const headphones = { outputId: 25, name: "Headphones", volume: 32 };
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: () => pending.promise,
    set_muted: ({ muted }) => audioSample(4, { ...headphones, muted }),
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "68" } });
  fireEvent.change(slider, { target: { value: "73" } });
  await waitFor(() => expect(slider).toHaveValue("73"));
  await act(() => emit(deviceReadingEvent("bar-local"), audioSample(3, headphones)));
  await act(async () => pending.resolve(audioSample(2, { volume: 68 })));
  expect(screen.getByRole("slider", { name: "Volume" })).toHaveValue("32");
  expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
    { cmd: "set_volume", payload: { outputId: 12, percent: 68 } },
  ]);
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "Mute" })); });
  expect(calls).toContainEqual({ cmd: "set_muted", payload: { outputId: 25, muted: true } });
});

it("keeps Device entry points in the compact group with a crowded notched bar", async () => {
  const initial = state("capsules", true);
  mockCommands({
    bar_state: () => ({ ...initial, workspaces: { managing: true, rows: Array.from({ length: 12 }, (_, i) => ({ name: `Workspace with a long name ${i}`, displayId: "local", showing: i === 11, focused: i === 11, windows: 1 })) } }),
    device_reading: () => ({ ...reading, clock: { ...reading.clock, time: "10:42 AM" }, displayAwake: { sinceMs: minuteMs, stopChord: null } }),
  });
  render(<BarWindow />);
  const clock = await screen.findByRole("button", { name: /^Clock:/ });
  expect(clock).toHaveTextContent(/^10:42 AM$/);
  const trailing = clock.closest(".bar-trailing");
  expect(trailing?.parentElement).toHaveClass("bar-trailing-track");
  expect(trailing).toContainElement(screen.getByRole("button", { name: "Let the display sleep" }));
  expect(screen.getByRole("navigation", { name: "Workspaces" })).toHaveClass("bar-split");
  expect(screen.getByRole("button", { name: "3 more Workspaces" })).toBeInTheDocument();
});

it("moves the date and highlighted weekday together across a zone change", () => {
  const clock = { ...reading.clock, minuteMs: Date.UTC(2026, 11, 3, 23, 30) };
  const nextZone = { ...clock, offsetSeconds: 3600 };
  expect(currentWeek(clock).days[3].current).toBe(true);
  expect(currentWeek(nextZone).days[4].current).toBe(true);
  expect(clockDate(nextZone)).toBe(clockDate({ ...clock, minuteMs: clock.minuteMs + 3600_000 }));
  expect(clockDate(nextZone)).not.toBe(clockDate(clock));
});

it("starts the week on the system's first day and describes unavailable estimates", () => {
  expect(currentWeek({ ...reading.clock, firstWeekday: 0 }).days[4].current).toBe(true);
  expect(currentWeek({ ...reading.clock, firstWeekday: 6 }).days[5].current).toBe(true);
  expect(batteryStatus({ percent: 50, power: { kind: "discharging", minutes: null } })).toMatch(/estimating time/);
  expect(batteryStatus({ percent: 50, power: { kind: "charging", minutes: null } })).toMatch(/estimating time/);
  expect(batteryStatus({ percent: 100, power: { kind: "charged" } })).toBe("Fully charged");
  expect(batteryStatus({ percent: 80, power: { kind: "pluggedIn" } })).toMatch(/not charging/);
  expect(batteryStatus({ percent: 80, power: { kind: "charging", minutes: 60 } })).toMatch(/1 h until full/);
});

it("keeps the bar and panel battery summaries together across power sources", async () => {
  mockCommands({ bar_state: () => ({ ...state("rail-left"), panel: panelFor("battery") }), device_reading: () => reading });
  render(<BarWindow />);
  const card = await screen.findByRole("region", { name: "Battery" });
  const states = [
    { revision: 2, battery: { percent: 100, power: { kind: "pluggedIn" } }, status: "On power · not charging" },
    { revision: 3, battery: { percent: 100, power: { kind: "charged" } }, status: "Fully charged" },
    { revision: 4, battery: { percent: 100, power: { kind: "discharging", minutes: 60 } }, status: "On battery · about 1 h left" },
  ] satisfies { revision: number; battery: DeviceReading["battery"]; status: string }[];
  for (const { revision, battery, status } of states) {
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision, battery }));
    expect(screen.getByRole("button", { name: `Battery: 100%. ${status}` })).toBeInTheDocument();
    expect(card).toHaveTextContent(`100%${status}`);
  }
});

it("drops a hover the pointer left without a leave event once the panel closes", async () => {
  const initial = state("capsules");
  mockCommands({ bar_state: () => initial, device_reading: () => reading, bar_panel_open: () => null });
  render(<BarWindow />);
  const clock = await screen.findByRole("button", { name: /^Clock:/ });
  const bar = screen.getByRole("main");
  expect(bar).not.toHaveAttribute("data-hover");
  fireEvent.pointerMove(clock);
  expect(bar).toHaveAttribute("data-hover");
  fireEvent.click(clock);
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2, panel }));
  expect(bar).not.toHaveAttribute("data-hover");
  fireEvent.pointerMove(clock);
  expect(bar).toHaveAttribute("data-hover");
  // Another display's panel opened; this window never saw the pointer go.
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 3 }));
  expect(bar).not.toHaveAttribute("data-hover");
  fireEvent.pointerMove(clock);
  fireEvent.pointerLeave(bar);
  expect(bar).not.toHaveAttribute("data-hover");
});

it("keeps the panel's battery card class off the bar's battery widget", async () => {
  mockCommands({ bar_state: () => ({ ...state("capsules"), panel: panelFor("battery") }), device_reading: () => reading });
  render(<BarWindow />);
  const widget = await screen.findByRole("button", { name: /^Battery:/ });
  const card = screen.getByRole("region", { name: "Battery" });
  // device.css sizes the large glyph under the card's own class only; Vitest
  // loads no CSS, so this guards the class the rule depends on.
  expect(card).toHaveClass("bar-device-battery-card");
  expect(widget).not.toHaveClass("bar-device-battery-card");
});

it("shows unavailable readings in the Battery and Clock panels", async () => {
  const initial = state("full");
  mockCommands({ bar_state: () => ({ ...initial, panel: panelFor("battery") }), device_reading: () => ({ ...reading, battery: null, clock: null }) });
  render(<BarWindow />);
  expect(await within(await screen.findByRole("dialog", { name: "Battery" })).findByText("No battery")).toBeInTheDocument();
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2, panel: panelFor("clock") }));
  expect(within(screen.getByRole("dialog", { name: "Clock" })).getByText("Clock unavailable")).toBeInTheDocument();
});

it("pages the Clock panel between months with ISO week numbers across the year", async () => {
  mockCommands({ bar_state: () => ({ ...state("full"), panel: panelFor("clock") }), device_reading: () => reading });
  render(<BarWindow />);
  const calendar = within(await screen.findByRole("dialog", { name: "Clock" })).getByRole("region", { name: "Calendar" });
  const today = within(calendar).getByRole("button", { name: "Today" });
  const rows = () => within(calendar).getAllByRole("rowheader");
  const grid = () => within(calendar).getByRole("table");
  expect(today).toBeDisabled();
  expect(rows()).toHaveLength(6);
  const december = grid();
  expect(december).toHaveClass("bar-device-month-fade");

  fireEvent.click(within(calendar).getByRole("button", { name: "Next month" }));
  expect(within(calendar).getByRole("heading")).toHaveTextContent(monthCalendar(reading.clock, 1).title);
  expect(rows()[0]).toHaveTextContent("53");
  expect(rows()).toHaveLength(6);
  // The grid is replaced, so it crossfades in with the title.
  expect(grid()).not.toBe(december);
  expect(grid()).toHaveClass("bar-device-month-fade");
  expect(within(calendar).getByRole("heading")).toHaveClass("bar-device-month-fade");
  expect(within(calendar).queryByRole("cell", { current: "date" })).not.toBeInTheDocument();
  expect(today).toBeEnabled();
  fireEvent.click(within(calendar).getByRole("button", { name: "Previous month" }));
  fireEvent.click(within(calendar).getByRole("button", { name: "Previous month" }));
  expect(within(calendar).getByRole("heading")).toHaveTextContent(monthCalendar(reading.clock, -1).title);
  expect(rows()[0]).toHaveTextContent("44");
  expect(rows()).toHaveLength(6);

  fireEvent.click(today);
  expect(within(calendar).getByRole("heading")).toHaveTextContent(monthCalendar(reading.clock).title);
  expect(within(calendar).getByRole("cell", { current: "date" })).toHaveTextContent("3");
  expect(today).toBeDisabled();
});

it("numbers ISO weeks and starts every month grid on Monday, whatever the system's first weekday", () => {
  expect(isoWeek(new Date(Date.UTC(2021, 0, 3)))).toBe(53);
  expect(isoWeek(new Date(Date.UTC(2021, 0, 4)))).toBe(1);
  expect(isoWeek(new Date(Date.UTC(2024, 11, 30)))).toBe(1);
  const sunday = monthCalendar({ ...reading.clock, firstWeekday: 0 });
  expect(sunday.weeks[0].days[0].day).toBe("30");
  expect(sunday.weeks[0].days[0].inMonth).toBe(false);
  const last = sunday.weeks[sunday.weeks.length - 1].days;
  expect(sunday.weeks).toHaveLength(6);
  expect(last[last.length - 1].day).toBe("10");
  // Each row is one ISO week, so the Sunday that ends a week keeps its number.
  expect(sunday.weeks.map((week) => week.number)).toEqual([49, 50, 51, 52, 53, 1]);
  expect(monthCalendar(reading.clock).weekdays.map((day) => day.slice(0, 2))).toEqual(["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]);
});

it("reads battery health once when the Battery panel opens and shows the power source", async () => {
  const charging = { ...reading, battery: { percent: 64, power: { kind: "charging", minutes: 40 } } } satisfies DeviceReading;
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel: panelFor("battery") }),
    device_reading: () => charging,
    battery_health: () => ({ cycleCount: 1312, maxCapacity: 88, condition: "serviceRecommended", temperature: 31 }),
  });
  render(<BarWindow />);
  const dialog = await screen.findByRole("dialog", { name: "Battery" });
  const fact = (name: string) => within(dialog).getByText(name).nextElementSibling;
  await waitFor(() => expect(fact("Cycle count")).toHaveTextContent(/^1,?312$/));
  // The header names the power source and the state.
  expect(within(dialog).getByText("Power adapter")).toBeInTheDocument();
  expect(within(dialog).getByText("Charging")).toBeInTheDocument();
  expect(fact("Maximum capacity")).toHaveTextContent("88%");
  expect(fact("Temperature")).toHaveTextContent("31 °C");
  expect(fact("Condition")).toHaveTextContent("Service recommended");
  expect(fact("Condition")).toHaveAttribute("data-condition", "serviceRecommended");
  expect(dialog).toHaveTextContent("Charging · about 40 min until full");
  await act(() => emit(deviceReadingEvent("bar-local"), { ...charging, revision: 2, battery: { percent: 63, power: { kind: "discharging", minutes: 300 } } }));
  expect(within(dialog).getByText("Battery", { selector: ".bar-panel-subtitle" })).toBeInTheDocument();
  expect(within(dialog).getByText("On battery")).toBeInTheDocument();
  expect(calls.filter(({ cmd }) => cmd === "battery_health")).toHaveLength(1);
});

it("shows missing battery health as dashes", async () => {
  mockCommands({
    bar_state: () => ({ ...state("full"), panel: panelFor("battery") }),
    device_reading: () => reading,
    battery_health: () => ({ cycleCount: null, maxCapacity: null, condition: "normal" }),
  });
  render(<BarWindow />);
  const dialog = await screen.findByRole("dialog", { name: "Battery" });
  const fact = (name: string) => within(dialog).getByText(name).nextElementSibling;
  await waitFor(() => expect(fact("Condition")).toHaveTextContent("Normal"));
  // What the Mac does not report is left out, not shown as a dash.
  expect(within(dialog).queryByText("Cycle count")).not.toBeInTheDocument();
  expect(within(dialog).queryByText("Maximum capacity")).not.toBeInTheDocument();
  expect(within(dialog).queryByText("Temperature")).not.toBeInTheDocument();
});

it("switches between output devices from the Volume panel and follows the new default", async () => {
  let fail = false;
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    audio_outputs: () => [{ id: 12, name: "MacBook Pro Speakers" }, { id: 25, name: "AirPods Pro" }],
    set_audio_output: () => { if (fail) throw "There is no default sound output."; return null; },
  });
  render(<BarWindow />);
  const outputs = await screen.findByRole("region", { name: "Output devices" });
  const speakers = within(outputs).getByRole("button", { name: /MacBook Pro Speakers/ });
  const airpods = within(outputs).getByRole("button", { name: /AirPods Pro/ });
  expect(speakers).toHaveAttribute("aria-pressed", "true");
  expect(airpods).toHaveAttribute("aria-pressed", "false");
  expect(screen.getByRole("slider", { name: "Volume" })).toHaveFocus();

  fireEvent.click(speakers);
  expect(calls.some(({ cmd }) => cmd === "set_audio_output")).toBe(false);
  fireEvent.click(airpods);
  await waitFor(() => expect(calls).toContainEqual({ cmd: "set_audio_output", payload: { outputId: 25 } }));
  await act(() => emit(deviceReadingEvent("bar-local"), audioSample(2, { outputId: 25, name: "AirPods Pro", volume: 30 })));
  expect(within(outputs).getByRole("button", { name: /AirPods Pro/ })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("slider", { name: "Volume" })).toHaveValue("30");

  fail = true;
  fireEvent.click(within(outputs).getByRole("button", { name: /MacBook Pro Speakers/ }));
  expect(await within(outputs).findByRole("alert")).toHaveTextContent("There is no default sound output.");
});

it("hides the output picker with a single output", async () => {
  mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    audio_outputs: () => [{ id: 12, name: "MacBook Pro Speakers" }],
  });
  render(<BarWindow />);
  await screen.findByRole("slider", { name: "Volume" });
  await act(async () => {});
  expect(screen.queryByRole("region", { name: "Output devices" })).not.toBeInTheDocument();
});
