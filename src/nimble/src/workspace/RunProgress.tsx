import type { CSSProperties } from "react";
import { Icon } from "../app/icons";
import type { Activation } from "./api";
import { itemState, runSummary } from "./run";

interface Props {
  activation: Activation;
  busy: boolean;
  onCancel: () => void;
  onDone: () => void;
}

/** A launch or rearrange in place: a tick rail filling item by item, and each item's result. */
export default function RunProgress({ activation, busy, onCancel, onDone }: Props) {
  const restore = activation.mode === "restore";
  const switching = activation.mode === "switch";
  const running = activation.state === "running" || activation.state === "cancelling";
  const summary = runSummary(activation);
  return (
    <section className="wi-sec run" aria-label={restore ? "Rearranging windows" : switching ? "Switching bench" : "Launch progress"}>
      {activation.items.length > 0 && (
        <div className="rail" style={{ "--n": activation.items.length } as CSSProperties} aria-hidden="true">
          {activation.items.map((item) => <span key={item.id} className={`tick ${itemState(item, restore).tone}`}><i /></span>)}
        </div>
      )}
      <ol className="run-list" aria-label={restore ? "Windows" : "Things opening"}>
        {activation.items.map((item) => {
          const state = itemState(item, restore);
          return (
            <li key={item.id} className={state.tone}>
              <span className="st-dot" />
              <span className="run-name">{item.label}</span>
              <span className="run-st">{state.text}</span>
            </li>
          );
        })}
      </ol>
      <div className="run-foot">
        {running ? (
          <>
            <p className="run-sum" role="status">
              <span className="spin" />
              {activation.state === "cancelling" ? "Finishing this step…" : restore ? `Rearranging ${activation.profileName}…` : switching ? `Switching to ${activation.profileName}…` : `Launching ${activation.profileName}…`}
            </p>
            <button type="button" className="btn sm ghost" disabled={busy || activation.state === "cancelling"} onClick={onCancel}>
              {activation.state === "cancelling" ? "Finishing this step…" : "Cancel"}
            </button>
          </>
        ) : (
          <>
            <p className={`run-sum${summary.bad ? " bad" : ""}`} role="status">
              <Icon name={summary.bad ? "warn" : "check"} />
              {summary.text}
            </p>
            <button type="button" className="btn sm" onClick={onDone}>Done</button>
          </>
        )}
      </div>
    </section>
  );
}
