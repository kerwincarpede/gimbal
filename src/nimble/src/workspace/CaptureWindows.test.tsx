import { fireEvent, render, screen, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import CaptureWindows from "./CaptureWindows";
import type { OpenWindows } from "./api";

const open: OpenWindows = { available: true, reason: null, displays: [], windows: [
  { id: "one", app: { kind: "bundleId", id: "editor" }, appName: "Editor", title: "Code", displayId: "a", rect: { x: 0, y: 0, width: 50, height: 100 }, assignment: { state: "managed", desk: "Work", order: 1 } },
  { id: "two", app: { kind: "bundleId", id: "chat" }, appName: "Chat", title: "General", displayId: "a", rect: { x: 50, y: 0, width: 50, height: 100 }, assignment: { state: "skipped", reason: "Window management is disabled." } },
] };

it("offers workspace capture separately and reports selected and skipped assignments", () => {
  function Harness() {
    const [chosen, choose] = useState(new Set<string>());
    const [assignments, setAssignments] = useState(false);
    return <CaptureWindows open={open} chosen={chosen} onChoose={choose} assignments={assignments} onAssignments={setAssignments} />;
  }
  render(<Harness />);
  const rows = within(screen.getByRole("list", { name: "Open now" })).getAllByRole("checkbox");
  expect(rows[0]).not.toBeChecked();
  fireEvent.click(rows[0]);
  expect(rows[0]).toBeChecked();
  fireEvent.click(rows[0]);
  expect(rows[0]).not.toBeChecked();
  expect(screen.queryByText("Work · position 2")).not.toBeInTheDocument();
  fireEvent.click(screen.getByLabelText("Capture workspace and order"));
  expect(screen.getByText("Work · position 2")).toBeInTheDocument();
  expect(screen.getByText("Window management is disabled.")).toBeInTheDocument();
  fireEvent.click(rows[1]);
  expect(rows[1]).toBeChecked();
});

describe("empty capture", () => {
  it("shows an empty list", () => {
    render(<CaptureWindows open={{ ...open, windows: [] }} chosen={new Set()} onChoose={() => {}} assignments onAssignments={() => {}} />);
    expect(screen.getByText("No windows are open.")).toBeInTheDocument();
  });
});
