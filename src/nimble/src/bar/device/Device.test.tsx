import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { BAR_STATE_EVENT, type BarLayout, type BarPanel, type BarState } from "../api";
import BarWindow from "../BarWindow";
import * as workspaceButtons from "../WorkspaceButtons";
import { deviceReadingEvent, type DeviceReading } from "./api";
import { batteryStatus, clockDate, currentWeek } from "./format";

const minuteMs = Date.UTC(2026, 11, 3, 10, 42);
const audio = { outputId: 12, name: "MacBook Pro Speakers", volume: 45, volumeSettable: true, muted: false, muteSettable: true };
const reading = { revision: 1, clock: { time: "10:42", minuteMs, offsetSeconds: 0, firstWeekday: 1 }, battery: { percent: 82, power: { kind: "discharging", minutes: 370 } }, audio } satisfies DeviceReading;
const panel: BarPanel = { id: "device", session: 2, width: 440, height: 340, inset: 0, lastStart: 800, overview: null };
const state = (layout: BarLayout, narrow = false): BarState => ({
  display: { id: "local", layout, notchWidth: layout === "wings" ? 160 : 0, notchHeight: layout === "wings" ? 32 : 0, notchOffset: 0, narrow, widgets: [] },
  panel: null,
  revision: 1,
  workspaces: { managing: true, rows: [{ name: "Code", displayId: "local", focused: true, showing: true, windows: 1 }] },
});

beforeEach(() => mockWindows("bar-local"));

it.each([
  { layout: "wings", slot: ".bar-trailing", name: /^Clock:/ },
  { layout: "full", slot: ".bar-trailing", name: /^Volume:/ },
  { layout: "rail-left", slot: ".bar-rail-bottom", name: /^Battery:/ },
  { layout: "rail-right", slot: ".bar-rail-bottom", name: /^Clock:/ },
] as const)("opens Device from $name in the $layout layout", async ({ layout, slot, name }) => {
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
  expect(calls).toContainEqual({ cmd: "bar_panel_open", payload: { id: "device" } });
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2, panel }));
  const dialog = screen.getByRole("dialog", { name: "Device" });
  const week = within(dialog).getByRole("group", { name: "This week" });
  expect(week.children).toHaveLength(7);
  expect(week.children[3]).toHaveAttribute("aria-current", "date");
  expect(dialog).toHaveTextContent("about 6 h 10 min left");
  expect(dialog).toHaveTextContent("Output · MacBook Pro Speakers");
  expect(trigger).toHaveAttribute("aria-expanded", "true");
  fireEvent.keyDown(dialog, { key: "Escape" });
  expect(calls).toContainEqual(expect.objectContaining({ cmd: "bar_panel_close" }));
});

it("moves the date to the panel on a narrow display and omits a missing battery", async () => {
  const initial = state("wings", true);
  mockCommands({ bar_state: () => ({ ...initial, panel, workspaces: { managing: false, rows: [] } }), device_reading: () => ({ ...reading, battery: null, audio: { ...audio, volume: null, volumeSettable: false, muteSettable: false } }) });
  render(<BarWindow />);
  const clock = await screen.findByRole("button", { name: /^Clock:/ });
  expect(clock).toHaveTextContent(/^10:42$/);
  expect(screen.queryByText(clockDate(reading.clock))).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Battery:/ })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Volume unavailable" })).toBeInTheDocument();
  const dialog = screen.getByRole("dialog", { name: "Device" });
  expect(within(dialog).queryByRole("region", { name: "Battery" })).not.toBeInTheDocument();
  expect(within(dialog).getByRole("slider", { name: "Volume" })).toBeDisabled();
  expect(within(dialog).getByRole("button", { name: "Mute" })).toBeDisabled();
});

it("writes volume and mute, showing the same pushed results in the bar and panel", async () => {
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: () => null,
    set_muted: () => null,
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
  await act(async () => {}); // The writes resolved but the native event has not arrived.
  expect(slider).toHaveValue("61");
  expect(screen.getByRole("button", { name: "Volume: 45%" })).toBeInTheDocument();
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, battery: { percent: 83, power: { kind: "charging", minutes: 25 } }, audio: { ...audio, volume: 61, muted: true } }));
  expect(screen.getByRole("button", { name: "Volume: 61%, muted" })).toBeInTheDocument();
  expect(slider).toHaveValue("61");
  expect(mute).toHaveAttribute("aria-pressed", "true");
  expect(screen.getByRole("button", { name: /Battery: 83%.*until full/ })).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Battery" })).toHaveTextContent("about 25 min until full");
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

it("does not treat an old matching value as confirmation of a queued write", async () => {
  let resolveFirst: (value: null) => void = () => {};
  const first = new Promise<null>((resolve) => { resolveFirst = resolve; });
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: ({ percent }) => percent === 61 ? first : null,
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "61" } });
  fireEvent.change(slider, { target: { value: "45" } });
  vi.useFakeTimers();
  try {
    await act(async () => { resolveFirst(null); await first; });
    await act(() => vi.advanceTimersByTimeAsync(850));
    expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
      { cmd: "set_volume", payload: { outputId: 12, percent: 61 } },
    ]);
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2 }));
    expect(slider).toHaveValue("45");
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 3, audio: { ...audio, volume: 61 } }));
    expect(slider).toHaveValue("45");
    expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
      { cmd: "set_volume", payload: { outputId: 12, percent: 61 } },
      { cmd: "set_volume", payload: { outputId: 12, percent: 45 } },
    ]);
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 4 }));
    expect(slider).toHaveValue("45");
    await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 5, audio: { ...audio, volume: 39 } }));
    expect(slider).toHaveValue("39");
  } finally {
    vi.useRealTimers();
  }
});

it("still writes the final slider value when the panel closes mid-drag", async () => {
  const initial = state("full");
  const calls = mockCommands({
    bar_state: () => ({ ...initial, panel }),
    device_reading: () => reading,
    bar_panel_close: () => null,
    set_volume: () => null,
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "68" } });
  fireEvent.change(slider, { target: { value: "73" } });
  fireEvent.keyDown(slider, { key: "Escape" });
  await act(() => emit(BAR_STATE_EVENT, { ...initial, revision: 2 }));
  expect(slider).not.toBeInTheDocument();
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, audio: { ...audio, volume: 68 } }));
  expect(calls).toContainEqual({ cmd: "set_volume", payload: { outputId: 12, percent: 73 } });
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 3, audio: { ...audio, volume: 73 } }));
  expect(screen.getByRole("button", { name: "Volume: 73%" })).toBeInTheDocument();
});

it("drops a queued slider change when the default output changes", async () => {
  let resolveWrite: (value: null) => void = () => {};
  const pending = new Promise<null>((resolve) => { resolveWrite = resolve; });
  const calls = mockCommands({
    bar_state: () => ({ ...state("full"), panel }),
    device_reading: () => reading,
    set_volume: () => pending,
    set_muted: () => null,
  });
  render(<BarWindow />);
  const slider = await screen.findByRole("slider", { name: "Volume" });
  fireEvent.change(slider, { target: { value: "68" } });
  fireEvent.change(slider, { target: { value: "73" } });
  expect(slider).toHaveValue("73");
  await act(() => emit(deviceReadingEvent("bar-local"), { ...reading, revision: 2, audio: { ...audio, outputId: 25, name: "Headphones", volume: 32 } }));
  await act(async () => { resolveWrite(null); await pending; });
  expect(screen.getByRole("slider", { name: "Volume" })).toHaveValue("32");
  expect(calls.filter(({ cmd }) => cmd === "set_volume")).toEqual([
    { cmd: "set_volume", payload: { outputId: 12, percent: 68 } },
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Mute" }));
  expect(calls).toContainEqual({ cmd: "set_muted", payload: { outputId: 25, muted: true } });
});

it("keeps Device entry points in the compact group with a crowded notched bar", async () => {
  const initial = state("wings", true);
  mockCommands({
    bar_state: () => ({ ...initial, workspaces: { managing: true, rows: Array.from({ length: 12 }, (_, i) => ({ name: `Workspace with a long name ${i}`, displayId: "local", showing: i === 11, focused: i === 11, windows: 1 })) } }),
    device_reading: () => ({ ...reading, clock: { ...reading.clock, time: "10:42 AM" } }),
  });
  render(<BarWindow />);
  const clock = await screen.findByRole("button", { name: /^Clock:/ });
  expect(clock).toHaveTextContent(/^10:42 AM$/);
  expect(clock.closest(".bar-trailing")).toContainElement(screen.getByRole("button", { name: "Close Workspace bar" }));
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
