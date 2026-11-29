import type { Activation, ItemResult, LayoutOutcome, PlacementResult } from "./api";

const ITEM_TEXT: Record<ItemResult["state"], string> = {
  pending: "Waiting",
  running: "Starting",
  cancelled: "Skipped after cancellation",
  handedOff: "Handed to the system",
  reused: "Already running",
  alreadyRequested: "Launch already requested",
  completed: "Completed",
  unavailable: "No target on this platform",
  failed: "Failed",
};

const PLACEMENT_LABEL: Record<PlacementResult["state"], string> = {
  restored: "Restored",
  fallback: "Fallback display",
  skipped: "Not placed",
};

function layoutHasIssue(layout: LayoutOutcome | null | undefined): boolean {
  return !!layout && layout.state !== "restored";
}

function activationText({ state, mode, items, layout }: Activation): string {
  const restore = mode === "restore";
  if (state === "running") return restore ? "Restoring layout…" : "Activating…";
  if (state === "cancelling") return "Stopping after the current item…";
  if (state === "cancelled") return restore ? "Layout restore cancelled." : "Activation cancelled.";
  if (restore) {
    if (!layout || layout.state === "restored") return "Layout restored.";
    if (layout.state === "partial") return "Layout restored partially.";
    return "Layout could not be restored.";
  }
  if (
    items.some(({ result }) => result.state === "failed" || result.state === "unavailable") ||
    layoutHasIssue(layout)
  ) {
    return "Activation finished with issues.";
  }
  return "Activation finished.";
}

/** Displays the current or most recent activation or layout restore and its per-item results. */
export default function ActivationProgress({
  activation,
  busy,
  onCancel,
}: {
  activation: Activation;
  busy: boolean;
  onCancel: () => void;
}) {
  const settled = activation.items.filter(
    ({ result }) => result.state !== "pending" && result.state !== "running",
  ).length;
  return (
    <section className="workspace-card workspace-activation" aria-label="Activation progress">
      <h3>{activation.profileName}</h3>
      <div className="workspace-row">
        <p role="status">{activationText(activation)}</p>
        {activation.state === "running" && (
          <button type="button" disabled={busy} onClick={onCancel}>
            Cancel activation
          </button>
        )}
      </div>
      {activation.items.length > 0 && (
        <progress
          aria-label="Activation items processed"
          value={settled}
          max={activation.items.length}
        />
      )}
      {activation.layout && (
        <div
          className={`layout-outcome is-${activation.layout.state}`}
          role={activation.layout.state === "failed" ? "alert" : "status"}
        >
          {activation.layout.message}
        </div>
      )}
      {activation.items.length > 0 && (
        <ol className="workspace-list" aria-label="Activation items">
          {activation.items.map(({ id, label, result, placements }) => (
            <li key={id}>
              <strong>{label}</strong>
              {!(activation.mode === "restore" && placements && placements.length > 0 && result.state !== "failed") && (
                <div className={result.state === "failed" ? "field-problem" : "workspace-item-status"}>
                  {result.state === "failed" ? result.reason : ITEM_TEXT[result.state]}
                </div>
              )}
              {placements && placements.length > 0 && (
                <ul className="layout-placement-results" aria-label={`${label} placements`}>
                  {placements.map((placement, index) => (
                    <li
                      key={`${id}-p-${index}`}
                      className={placement.state === "skipped" ? "field-problem" : "workspace-item-status"}
                    >
                      <span className={`layout-badge is-${placement.state}`}>
                        {PLACEMENT_LABEL[placement.state]}
                      </span>{" "}
                      {placement.message}
                    </li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ol>
      )}
    </section>
  );
}
