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

const minuteMs = new Date(2026, 11, 3, 10, 42).valueOf();
const audio = { name: "MacBook Pro Speakers", volume: 45, volumeSettable: true, muted: false, muteSettable: true };
const reading = { revision: 1, clock: { time: "10:42", minuteMs, firstWeekday: 1 }, battery: { percent: 82, power: { kind: "discharging", minutes: 370 } }, audio } satisfies DeviceReading;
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
  expect(screen.queryByText(clockDate(minuteMs))).not.toBeInTheDocument();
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
  expect(clock).toHaveTextContent(clockDate(minuteMs));
  expect(slider).toHaveValue("45");
  workspace.mockClear();
  fireEvent.change(slider, { target: { value: "61" } });
  fireEvent.click(mute);
  expect(calls).toContainEqual({ cmd: "set_volume", payload: { percent: 61 } });
  expect(calls).toContainEqual({ cmd: "set_muted", payload: { muted: true } });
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
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not change mute");
});

it("starts the week on the system's first day and describes unavailable estimates", () => {
  expect(currentWeek(minuteMs, 0).days[4].current).toBe(true);
  expect(currentWeek(minuteMs, 6).days[5].current).toBe(true);
  expect(batteryStatus({ percent: 50, power: { kind: "discharging", minutes: null } })).toMatch(/estimating time/);
  expect(batteryStatus({ percent: 50, power: { kind: "charging", minutes: null } })).toMatch(/estimating time/);
  expect(batteryStatus({ percent: 100, power: { kind: "charged" } })).toBe("Fully charged");
  expect(batteryStatus({ percent: 80, power: { kind: "onPower" } })).toMatch(/not charging/);
  expect(batteryStatus({ percent: 80, power: { kind: "charging", minutes: 60 } })).toMatch(/1 h until full/);
});
