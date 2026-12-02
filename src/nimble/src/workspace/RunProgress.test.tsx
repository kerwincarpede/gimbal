import { fireEvent, render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Activation, ItemProgress } from "./api";
import RunProgress from "./RunProgress";

const items: ItemProgress[] = [
  { id: "a", label: "Figma", result: { state: "completed" } },
  { id: "b", label: "Slack", result: { state: "running" } },
  { id: "c", label: "Docs", result: { state: "pending" } },
];

function activation(patch: Partial<Activation> = {}): Activation {
  return { id: 7, profileName: "Client work", mode: "activate", state: "running", items, ...patch };
}

function renderRun(run: Activation, busy = false) {
  const onCancel = vi.fn();
  const onDone = vi.fn();
  const view = render(<RunProgress activation={run} busy={busy} onCancel={onCancel} onDone={onDone} />);
  return { ...view, onCancel, onDone };
}

describe("RunProgress", () => {
  it("shows each item's state while a launch runs, and cancels it", () => {
    const { container, onCancel } = renderRun(activation());
    expect(screen.getByRole("region", { name: "Launch progress" })).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Things opening" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map((row) => row.textContent)).toEqual(["Figma✓ Opened", "SlackOpening…", "DocsWaiting"]);
    expect(rows.map((row) => row.className)).toEqual(["ok", "opening", ""]);
    expect(container.querySelectorAll(".rail .tick")).toHaveLength(3);

    expect(screen.getByRole("status")).toHaveTextContent("Launching Client work…");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("cannot cancel while busy", () => {
    renderRun(activation(), true);
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
  });

  it("finishes the current step after a cancel", () => {
    renderRun(activation({ state: "cancelling" }));
    expect(screen.getByRole("status")).toHaveTextContent("Finishing this step…");
    expect(screen.getByRole("button", { name: "Finishing this step…" })).toBeDisabled();
  });

  it("says what a finished launch did and closes with Done", () => {
    const { onDone } = renderRun(
      activation({
        state: "finished",
        items: [
          { id: "a", label: "Figma", result: { state: "completed" } },
          { id: "b", label: "Slack", result: { state: "reused" } },
        ],
      }),
    );
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("Client work is ready · 2 of 2");
    expect(status).not.toHaveClass("bad");
    expect(screen.queryByRole("button", { name: "Cancel" })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onDone).toHaveBeenCalledTimes(1);
  });

  it("marks a launch with problems", () => {
    renderRun(
      activation({
        state: "finished",
        items: [
          { id: "a", label: "Figma", result: { state: "failed", reason: "It quit." } },
          { id: "b", label: "Slack", result: { state: "unavailable" } },
        ],
      }),
    );
    expect(screen.getByText("! Failed · It quit.")).toBeInTheDocument();
    expect(screen.getByText("Skipped · not set up here")).toBeInTheDocument();
    const status = screen.getByRole("status");
    expect(status).toHaveTextContent("Client work is ready · 0 of 2 · 1 problem · 1 skipped");
    expect(status).toHaveClass("bad");
  });

  it("names a cancelled launch", () => {
    renderRun(activation({ state: "cancelled", items: [{ id: "a", label: "Figma", result: { state: "cancelled" } }] }));
    expect(screen.getByRole("status")).toHaveTextContent("Cancelled · 0 opened, 1 skipped. Anything already open stays open.");
  });

  it("follows a rearrange", () => {
    const { unmount } = renderRun(
      activation({
        mode: "restore",
        items: [{ id: "a", label: "Figma", result: { state: "completed" }, placements: [{ state: "restored", message: "Window restored on Studio Display." }] }],
      }),
    );
    expect(screen.getByRole("region", { name: "Rearranging windows" })).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Windows" })).getByText("✓ Placed on Studio Display")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Rearranging Client work…");
    unmount();

    renderRun(activation({ mode: "restore", state: "finished", layout: { state: "partial", message: "One window stayed put." } }));
    expect(screen.getByRole("status")).toHaveTextContent("One window stayed put.");
    expect(screen.getByRole("status")).toHaveClass("bad");
  });

  it("follows a warm switch", () => {
    renderRun(
      activation({
        mode: "switch",
        state: "running",
        items: [
          { id: "a", label: "Figma", result: { state: "reused" }, placements: [{ state: "preserved", message: "Kept existing window." }] },
          { id: "b", label: "Docs", result: { state: "skipped" } },
        ],
      }),
    );
    expect(screen.getByRole("region", { name: "Switching bench" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Switching to Client work…");
    expect(screen.getByText("✓ Already running · kept in place")).toBeInTheDocument();
    expect(screen.getByText("Skipped · stays as is")).toBeInTheDocument();
  });

  it("leaves out the rail when nothing runs", () => {
    const { container } = renderRun(activation({ state: "finished", items: [] }));
    expect(container.querySelector(".rail")).toBeNull();
    expect(screen.getByRole("status")).toHaveTextContent("Client work is ready · 0 of 0");
  });

  it("shows Excluded · not positioned without an error prefix on rearrange and launch", () => {
    const { unmount } = renderRun(
      activation({
        mode: "restore",
        state: "finished",
        items: [
          { id: "a", label: "Grab-it", result: { state: "unavailable" }, placements: [{ state: "skipped", message: "Excluded · not positioned" }] },
        ],
        layout: { state: "unavailable", message: "No windows were moved (1 placement skipped)." },
      }),
    );
    expect(screen.getByText("Excluded · not positioned")).toBeInTheDocument();
    expect(screen.queryByText("! Excluded · not positioned")).not.toBeInTheDocument();
    unmount();

    renderRun(
      activation({
        mode: "activate",
        state: "finished",
        items: [
          { id: "a", label: "Grab-it", result: { state: "handedOff" }, placements: [{ state: "skipped", message: "Excluded · not positioned" }] },
        ],
        layout: { state: "unavailable", message: "No windows were moved (1 placement skipped)." },
      }),
    );
    expect(screen.getByText("✓ Opened · Excluded · not positioned")).toBeInTheDocument();
    expect(screen.queryByText(/Handed to the system/)).not.toBeInTheDocument();
  });

  it("greys a launched app that is excluded instead of calling it placed", () => {
    renderRun(
      activation({
        mode: "activate",
        state: "finished",
        items: [
          { id: "a", label: "Grab-it", result: { state: "completed" }, placements: [{ state: "skipped", message: "Excluded · not positioned" }] },
          { id: "b", label: "Ghostty", result: { state: "completed" }, placements: [{ state: "restored", message: "Window restored on HISENSE." }] },
        ],
      }),
    );
    expect(screen.getByText("✓ Opened · Excluded · not positioned")).toBeInTheDocument();
    expect(screen.getByText("✓ Opened · placed on HISENSE")).toBeInTheDocument();
  });
});
