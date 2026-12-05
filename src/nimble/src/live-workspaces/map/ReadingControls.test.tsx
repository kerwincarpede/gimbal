import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { BarSettingsRequest, BarSettingsStatus } from "../../bar/api";
import { mockCommands } from "../../test/mockCommands";
import { ReadingControls } from "./BarFocusPanes";

describe("a reading's pane", () => {
  it("shows, hides and moves the reading on that display only", async () => {
    let widgets = [{ id: "cpu", enabled: true }, { id: "clock", enabled: true }];
    const requests: BarSettingsRequest[] = [];
    const status = (): BarSettingsStatus => ({ enabled: true, menuBarAutoHide: false, displays: [
      { id: "D", name: "DELL", notched: false, layout: "auto", widgets },
      { id: "B", name: "Built-in", notched: true, layout: "auto", widgets: [] },
    ] });
    mockCommands({ bar_settings: (request) => {
      requests.push(request);
      if (request.display?.widgets) widgets = request.display.widgets;
      return status();
    } });
    const onChanged = vi.fn();
    render(<ReadingControls part="clock" displayId="D" place="DELL" onChanged={onChanged} />);
    const toggle = await screen.findByRole("switch", { name: "Show Clock on DELL" });
    expect(screen.queryByRole("switch", { name: "Workspace bar" })).toBeNull();
    fireEvent.click(toggle);
    await waitFor(() => expect(onChanged).toHaveBeenCalled());
    const saved = requests.find((request) => request.display);
    expect(saved?.display?.id).toBe("D");
    expect(saved?.display?.widgets?.find((widget) => widget.id === "clock")?.enabled).toBe(false);
    expect(saved).not.toHaveProperty("enabled");
    await waitFor(() => expect(screen.getByRole("switch", { name: "Show Clock on DELL" })).toHaveAttribute("aria-checked", "false"));
    expect(screen.getByRole("button", { name: "Move left" })).toBeDisabled();
    expect(screen.getByText("Hidden. Show it to move it.")).toBeVisible();
    fireEvent.click(screen.getByRole("switch", { name: "Show Clock on DELL" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Move left" })).toBeEnabled());
    fireEvent.click(screen.getByRole("button", { name: "Move left" }));
    await waitFor(() => expect(requests.filter((request) => request.display)).toHaveLength(3));
  });
});
