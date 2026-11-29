import type { Activation, ItemResult } from "./api";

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

function activationText({ state, items }: Activation): string {
  if (state === "running") return "Activating…";
  if (state === "cancelling") return "Stopping after the current item…";
  if (state === "cancelled") return "Activation cancelled.";
  if (items.some(({ result }) => result.state === "failed" || result.state === "unavailable")) {
    return "Activation finished with issues.";
  }
  return "Activation finished.";
}

/** Displays the current or most recent activation and its per-item results. */
export default function ActivationProgress({ activation, busy, onCancel }: {
  activation: Activation;
  busy: boolean;
  onCancel: () => void;
}) {
  const settled = activation.items.filter(({ result }) => result.state !== "pending" && result.state !== "running").length;
  return (
    <section className="workspace-card workspace-activation" aria-label="Activation progress">
      <h3>{activation.profileName}</h3>
      <div className="workspace-row">
        <p role="status">{activationText(activation)}</p>
        {activation.state === "running" && <button type="button" disabled={busy} onClick={onCancel}>Cancel activation</button>}
      </div>
      <progress aria-label="Activation items processed" value={settled} max={activation.items.length} />
      <ol className="workspace-list" aria-label="Activation items">
        {activation.items.map(({ id, label, result }) => (
          <li key={id}>
            <strong>{label}</strong>
            <div className={result.state === "failed" ? "field-problem" : "workspace-item-status"}>
              {result.state === "failed" ? result.reason : ITEM_TEXT[result.state]}
            </div>
          </li>
        ))}
      </ol>
    </section>
  );
}
