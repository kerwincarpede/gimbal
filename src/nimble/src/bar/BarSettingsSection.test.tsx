import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { resetSettings } from "../runtime/settingStore";
import { mockCommands } from "../test/mockCommands";
import BarSettingsSection from "./BarSettingsSection";

it("reads the macOS preference and persists the Workspace bar switch", async () => {
  let enabled = false;
  let menuBarAutoHide = false;
  const calls = mockCommands({
    bar_settings: (request) => {
      enabled = request.enabled ?? enabled;
      return { enabled, menuBarAutoHide, displays: [] };
    },
  });
  render(<BarSettingsSection />);
  const setting = screen.getByRole("switch", { name: "Show Workspace bar" });
  expect(setting).toBeDisabled();
  const link = await screen.findByRole("button", { name: "Open System Settings" });
  expect(setting).not.toBeDisabled();
  expect(setting).not.toBeChecked();

  fireEvent.click(link);
  expect(calls).toContainEqual({ cmd: "bar_settings", payload: { openMenuBarSettings: true } });
  menuBarAutoHide = true;
  await act(() => { fireEvent(window, new Event("focus")); });
  expect(link).not.toBeInTheDocument();

  fireEvent.click(setting);
  await waitFor(() => expect(setting).toBeChecked());
  expect(calls).toContainEqual({ cmd: "bar_settings", payload: { enabled: true } });
});

it("saves each display's layout and widget choices on its own", async () => {
  const displays = [
    { id: "built-in", name: "Built-in Display", notched: true, layout: "auto" as const, widgets: [] },
    { id: "external", name: "Studio Display", notched: false, layout: "rail-left" as const, widgets: [] },
  ];
  const calls = mockCommands({
    bar_settings: () => ({ enabled: true, menuBarAutoHide: true, displays }),
  });
  render(<BarSettingsSection />);
  const external = await screen.findByRole("region", { name: "Studio Display bar" });
  expect(within(external).getByRole("radio", { name: "Left rail" })).toBeChecked();
  expect(within(screen.getByRole("region", { name: "Built-in Display bar" })).getByRole("radio", { name: "Default" })).toBeChecked();

  fireEvent.click(within(external).getByRole("radio", { name: "Centre wing" }));
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "bar_settings",
    payload: { display: { id: "external", layout: "centre-wing" } },
  }));

  fireEvent.click(screen.getByRole("switch", { name: "Show Workspaces on Studio Display" }));
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "bar_settings",
    payload: {
      display: {
        id: "external",
        widgets: [
          { id: "frontApp", enabled: true },
          { id: "workspaces", enabled: false },
          { id: "cpu", enabled: true },
          { id: "memory", enabled: true },
          { id: "ai", enabled: false },
          { id: "battery", enabled: true },
          { id: "volume", enabled: true },
          { id: "clock", enabled: true },
        ],
      },
    },
  }));
  expect(screen.getByRole("button", { name: "Move Front app earlier on Studio Display" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Move Workspaces earlier on Studio Display" })).toBeEnabled();
});

it("opts in to providers one at a time and saves the check interval", async () => {
  resetSettings({ aiUsage: { refreshCommand: "old --write", display: "byProvider" } });
  const calls = mockCommands({
    bar_settings: () => ({ enabled: true, menuBarAutoHide: true, displays: [] }),
    runtime_request: () => ({ revision: "r1" }),
  });
  render(<BarSettingsSection />);
  const interval = await screen.findByRole("combobox", { name: "Check interval" });
  const saved = (providers: string[], intervalMinutes: number) => ({
    cmd: "runtime_request",
    payload: { request: { kind: "setSetting", key: "aiUsage", value: { providers, intervalMinutes, display: "byProvider" } } },
  });
  expect(interval).toHaveValue("5");
  expect(screen.getAllByRole("button", { name: /^Add / })).toHaveLength(4);

  fireEvent.click(screen.getByRole("button", { name: "Add GitHub Copilot" }));
  await waitFor(() => expect(calls).toContainEqual(saved(["copilot"], 5)));
  fireEvent.change(interval, { target: { value: "1" } });
  await waitFor(() => expect(calls).toContainEqual(saved(["copilot"], 1)));
  fireEvent.click(screen.getByRole("button", { name: "Remove GitHub Copilot" }));
  await waitFor(() => expect(calls).toContainEqual(saved([], 1)));
});

it("offers By provider by default and saves Lowest balance without changing providers", async () => {
  resetSettings({ aiUsage: { providers: ["codex"], intervalMinutes: 15 } });
  const calls = mockCommands({
    bar_settings: () => ({ enabled: true, menuBarAutoHide: true, displays: [] }),
    runtime_request: () => ({ revision: "r1" }),
  });
  render(<BarSettingsSection />);
  const group = await screen.findByRole("radiogroup", { name: "AI usage display" });
  expect(within(group).getByRole("radio", { name: "By provider" })).toHaveAttribute("aria-checked", "true");
  expect(screen.getByText("Each provider's mark and its lowest remaining balance.")).toBeInTheDocument();

  fireEvent.click(within(group).getByRole("radio", { name: "Lowest balance" }));
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "runtime_request",
    payload: { request: { kind: "setSetting", key: "aiUsage", value: { providers: ["codex"], intervalMinutes: 15, display: "lowest" } } },
  }));
  expect(within(group).getByRole("radio", { name: "Lowest balance" })).toHaveAttribute("aria-checked", "true");

  fireEvent.click(within(group).getByRole("radio", { name: "By provider" }));
  await waitFor(() => expect(calls).toContainEqual({
    cmd: "runtime_request",
    payload: { request: { kind: "setSetting", key: "aiUsage", value: { providers: ["codex"], intervalMinutes: 15, display: "byProvider" } } },
  }));
});

it("keeps Default read-only and edits a user preset live", async () => {
  const { storedPreset, DEFAULT_PRESET } = await import("./preset");
  const values = storedPreset(DEFAULT_PRESET);
  let active = "Default";
  let presets = [{ name: "Default", readOnly: true, values }];
  const calls = mockCommands({
    bar_settings: (request) => {
      const change = request.preset;
      const saved = change?.save;
      if (saved) presets = [...presets.filter((entry) => entry.name !== saved.name), { name: saved.name, readOnly: false, values: saved.values }];
      if (change?.select) active = change.select;
      return { enabled: true, menuBarAutoHide: true, displays: [], preset: active, presets };
    },
  });
  render(<BarSettingsSection />);
  const height = await screen.findByRole("slider", { name: "Height" });
  expect(height).toBeDisabled();
  expect(screen.getByRole("button", { name: "Delete" })).toBeDisabled();

  fireEvent.click(screen.getByRole("button", { name: "Duplicate" }));
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Preset" })).toHaveValue("Default copy"));
  expect(calls).toContainEqual({ cmd: "bar_settings", payload: { preset: { save: { name: "Default copy", values }, select: "Default copy" } } });

  const editable = screen.getByRole("slider", { name: "Height" });
  expect(editable).not.toBeDisabled();
  fireEvent.change(editable, { target: { value: "28" } });
  await waitFor(() => expect(calls).toContainEqual({ cmd: "bar_settings", payload: { preset: { save: { name: "Default copy", values: { ...values, capH: 2800 } } } } }));
  expect(within(screen.getByRole("group", { name: "Shape" })).getByText("28 pt")).toBeInTheDocument();
});
