import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { PlacementDestination, WorkspacePicker } from "./Destinations";
import type { Placement, SavedLayout } from "./api";

const placement: Placement = { id: "p", itemId: "app", title: "Code", displayId: "gone", desk: "old", rect: { x: 0, y: 0, width: 50, height: 100 } };
const layout: SavedLayout = { platform: "macos", displays: ["live", "gone"], displayNames: { gone: "Office" }, placements: [placement] };

describe("workspace destinations", () => {
  it("edits and clears a workspace or landing target, retaining unknown names", () => {
    function Harness() {
      const [value, change] = useState<string | null>("old");
      return <WorkspacePicker label="Landing Workspace" empty="No landing Workspace" names={["Code", "Mail"]} value={value} onChange={change} />;
    }
    render(<Harness />);
    const picker = screen.getByLabelText("Landing Workspace");
    expect(picker).toHaveValue("old");
    expect(screen.getByText("Workspace “old” is no longer configured.")).toBeInTheDocument();
    fireEvent.change(picker, { target: { value: "Code" } });
    expect(picker).toHaveValue("Code");
    expect(screen.queryByText(/no longer configured/)).not.toBeInTheDocument();
    fireEvent.change(picker, { target: { value: "" } });
    expect(picker).toHaveValue("");
  });

  it("reports disconnected displays and changes only the chosen destination", () => {
    const change = vi.fn();
    render(<PlacementDestination placement={placement} label="Editor" layout={layout} displays={{ platform: "macos", wayland: false, unavailable: null, displays: [{ id: "live", name: "Laptop", primary: true, workArea: { x: 0, y: 0, width: 1000, height: 800 } }] }} names={["Code"]} onChange={change} />);
    expect(screen.getByText("Display “Office” is disconnected.")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Editor Workspace"), { target: { value: "Code" } });
    expect(change).toHaveBeenLastCalledWith({ desk: "Code" });
    fireEvent.change(screen.getByLabelText("Editor Workspace"), { target: { value: "" } });
    expect(change).toHaveBeenLastCalledWith({ desk: null });
    fireEvent.change(screen.getByLabelText("Editor display"), { target: { value: "live" } });
    expect(change).toHaveBeenLastCalledWith({ displayId: "live" });
  });

  it("keeps targets when names or displays are unavailable and does not diagnose another platform", () => {
    const { rerender } = render(<PlacementDestination placement={placement} layout={layout} displays={null} names={null} onChange={() => {}} />);
    expect(screen.getByText(/Workspace names are unavailable/)).toBeInTheDocument();
    expect(screen.queryByText(/disconnected/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Workspace")).toHaveValue("old");
    rerender(<PlacementDestination placement={{ ...placement, desk: null }} layout={layout} displays={{ platform: "windows", displays: [], wayland: false, unavailable: null }} names={[]} onChange={() => {}} />);
    expect(screen.queryByText(/disconnected/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Workspace")).toHaveValue("");
  });
});
