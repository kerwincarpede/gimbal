import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import BarSettingsSection from "./BarSettingsSection";

it("reads the macOS preference and persists the Workspace bar switch", async () => {
  let enabled = false;
  let menuBarAutoHide = false;
  const calls = mockCommands({
    bar_settings: (request) => {
      enabled = request.enabled ?? enabled;
      return { enabled, menuBarAutoHide };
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
