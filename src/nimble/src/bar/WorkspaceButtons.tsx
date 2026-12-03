import { useId } from "react";
import type { WorkspaceSlot } from "./workspaces";

export function WorkspaceButton({ slot, onSwitch, onOverview, overviewOpen }: {
  slot: WorkspaceSlot;
  onSwitch: (name: string) => void;
  onOverview: (trigger: HTMLButtonElement) => void;
  overviewOpen: boolean;
}) {
  const descriptionId = useId();
  const { current, showingElsewhere, workspace, number } = slot;
  const label = `Workspace ${workspace.name}`;
  const position = current ? "Current on this display" : showingElsewhere ? "Showing on another display" : null;
  const windows = `${workspace.windows} ${workspace.windows === 1 ? "window" : "windows"}`;
  const description = position ? `${position}. ${windows}` : windows;

  return (
    <button
      type="button"
      className="bar-slot"
      onClick={(event) => current ? onOverview(event.currentTarget) : onSwitch(workspace.name)}
      data-panel-trigger={current || undefined}
      aria-haspopup={current ? "dialog" : undefined}
      aria-expanded={current ? overviewOpen : undefined}
      aria-label={label}
      aria-describedby={descriptionId}
      aria-current={current || undefined}
      title={`${label} · ${description}`}
      data-showing-elsewhere={showingElsewhere || undefined}
      data-occupied={workspace.windows > 0 || undefined}
    >
      <span id={descriptionId} hidden>{description}</span>
      <span>{number}</span>
      {current && number !== workspace.name && (
        <span className="bar-workspace-name">· {workspace.name}</span>
      )}
    </button>
  );
}
