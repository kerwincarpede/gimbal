import { useContext, type MouseEventHandler, type ReactNode } from "react";
import type { AiBalance } from "./api";
import { balanceText, summaryText } from "./format";
import { AiDisplayContext, AiSummaryContext, AiUsagePanelContext, useAiUsage } from "./useAiUsage";
import { ProviderMark } from "./ProviderMark";
import "./ai-usage.css";

const RADIUS = 6;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

/** Shares one subscription between the ring and the panel without re-rendering the bar for each push. */
export function AiUsageReadings({ children }: { children: ReactNode }) {
  const usage = useAiUsage();
  return (
    <AiDisplayContext value={usage?.display ?? "byProvider"}>
      <AiSummaryContext value={usage?.summary ?? null}>
        <AiUsagePanelContext value={usage}>{children}</AiUsagePanelContext>
      </AiSummaryContext>
    </AiDisplayContext>
  );
}

/** Each provider's mark and what it has left now, in provider-id order, as one control. A stale reading dims. */
function ProviderBalances({ balances, expanded, onClick }: {
  balances: AiBalance[];
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  const description = `AI usage: ${balances.map(balanceText).join("; ")}`;
  return (
    <button type="button" className="bar-slot bar-ai-reading bar-ai-providers" aria-label={description}
      aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger onClick={onClick}>
      {balances.map((balance) => {
        const state = balance.percent === null ? "none" : balance.stale ? "stale" : "live";
        return (
          <span key={balance.id} className="bar-ai-provider-balance" data-provider={balance.id} data-state={state} data-tone={balance.tone}>
            <ProviderMark id={balance.id} name={balance.name} />
            <span className="bar-ai-value" aria-hidden="true">{balance.percent === null ? "—" : `${balance.percent}%`}</span>
          </span>
        );
      })}
    </button>
  );
}

/** The ring: the lowest balance across providers, in the bar's left group or a rail. */
export function AiUsageWidget({ expanded, onClick }: {
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  const summary = useContext(AiSummaryContext);
  const display = useContext(AiDisplayContext);
  if (display === "byProvider" && summary && summary.balances.length > 0) {
    return <ProviderBalances balances={summary.balances} expanded={expanded} onClick={onClick} />;
  }
  const percent = summary?.percent ?? null;
  const description = summary ? summaryText(summary) : "AI usage: no reading";
  const state = percent === null ? "none" : summary?.stale ? "stale" : "live";
  return (
    <button type="button" className="bar-slot bar-ai-reading" aria-label={description}
      aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger
      data-state={state} data-tone={summary?.tone ?? "ok"} onClick={onClick}>
      <svg className="bar-ai-ring" viewBox="0 0 16 16" aria-hidden="true">
        <circle className="bar-ai-track" cx="8" cy="8" r={RADIUS} />
        {percent !== null && (
          <circle className="bar-ai-arc" cx="8" cy="8" r={RADIUS}
            strokeDasharray={`${(percent / 100) * CIRCUMFERENCE} ${CIRCUMFERENCE}`} />
        )}
      </svg>
      <span className="bar-ai-value" aria-hidden="true">{percent === null ? "AI —" : `${percent}%`}</span>
    </button>
  );
}
