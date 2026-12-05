import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ManagementStatus, NamedWorkspace } from "./api";
import ManagementStrip from "./ManagementStrip";
import WorkspaceInspector from "./WorkspaceInspector";

const row: NamedWorkspace = {
  name: "Code", color: null, display: "",
  enter: [], leave: [], keys: [], benches: [], commands: [],
};
const status: ManagementStatus = { ownership: "manager", permission: true, displays: [] };
const focused = [{ name: "Code", displayId: "main", active: true, focused: true, members: 1, parked: 0, fallback: false }];
const saving = "Wait for the current change to finish.";
const invalid = "Fix tiling.toml before switching.";

function inspector(overrides: Partial<ManagementStatus> = {}, editBlockedReason?: string) {
  return <WorkspaceInspector row={row} index={0} total={1} status={{ ...status, ...overrides }} benches={[]}
    saveStatus={null} editBlockedReason={editBlockedReason} edit={vi.fn()} rename={vi.fn()} remove={vi.fn()} switchTo={vi.fn()} />;
}

describe("Disabled action reasons", () => {
  it.each<{
    name: string; overrides: Partial<ManagementStatus>; blocked?: string; reason: string;
  }>([
    { name: "focused before paused, recovery and invalid settings", overrides: { workspaces: focused, paused: true, workspaceMode: "recoveryPending" }, blocked: invalid, reason: "This Workspace is already focused." },
    { name: "paused before recovery and saving", overrides: { paused: true, workspaceMode: "recoveryPending" }, blocked: saving, reason: "Resume window management to switch." },
    { name: "recovery before invalid settings", overrides: { workspaceMode: "recoveryPending" }, blocked: invalid, reason: "Bring your windows back before switching." },
    { name: "invalid settings", overrides: {}, blocked: invalid, reason: invalid },
    { name: "saving", overrides: {}, blocked: saving, reason: saving },
  ])("explains Switch to: $name", ({ overrides, blocked, reason }) => {
    render(inspector(overrides, blocked));
    expect(screen.getByRole("button", { name: "Switch to" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Switch to" })).toHaveAccessibleDescription(reason);
    expect(screen.getByText(reason)).toBeVisible();
  });

  it("leaves enabled Switch to without a disabled reason", () => {
    render(inspector());
    const button = screen.getByRole("button", { name: "Switch to" });
    expect(button).toBeEnabled();
    expect(button).not.toHaveAttribute("aria-describedby");
    expect(button).toHaveAccessibleDescription("");
  });

  it("describes busy Turn on and removes the description when ready", () => {
    const props = { status: { ...status, ownership: "disabled" as const }, empty: false,
      manage: vi.fn(), refresh: vi.fn(), openCode: vi.fn(), openKeys: vi.fn() };
    const view = render(<ManagementStrip {...props} busy />);
    expect(screen.getByRole("button", { name: "Turn on" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Turn on" })).toHaveAccessibleDescription(saving);
    expect(screen.getByText(saving)).toBeVisible();
    view.rerender(<ManagementStrip {...props} busy={false} />);
    expect(screen.getByRole("button", { name: "Turn on" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Turn on" })).not.toHaveAttribute("aria-describedby");
    expect(screen.queryByText(saving)).not.toBeInTheDocument();
  });

  it("puts the Workspace pane's actions on their own row under the plate and title", () => {
    render(inspector({ workspaces: focused }));
    const header = screen.getByRole("button", { name: "Rename Code" }).closest("header")!;
    expect(header).toHaveClass("ws-workspace-head");
    const [plate, title, actions] = Array.from(header.children);
    expect(plate).toHaveClass("ws-plate");
    expect(title).toHaveTextContent("Workspace 1 of 1 · Focused");
    expect(actions).toHaveClass("ws-actions");
    expect(actions).toHaveTextContent("This Workspace is already focused.");
  });
});
