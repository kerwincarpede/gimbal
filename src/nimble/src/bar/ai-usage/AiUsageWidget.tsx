import { useContext, type MouseEventHandler, type ReactNode } from "react";
import { ageText, summaryText } from "./format";
import { AiSummaryContext, AiUsagePanelContext, useAiUsage } from "./useAiUsage";
import "./ai-usage.css";

const RADIUS = 6;
const CIRCUMFERENCE = 2 * Math.PI * RADIUS;

/** Shares one subscription between the ring and the panel without re-rendering the bar for each push. */
export function AiUsageReadings({ children }: { children: ReactNode }) {
  const usage = useAiUsage();
  return (
    <AiSummaryContext value={usage?.summary ?? null}>
      <AiUsagePanelContext value={usage}>{children}</AiUsagePanelContext>
    </AiSummaryContext>
  );
}

/** The ring: the lowest balance across providers, in the bar's left group or a rail. */
export function AiUsageWidget({ expanded, onClick }: {
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  const summary = useContext(AiSummaryContext);
  const percent = summary?.percent ?? null;
  const description = summary ? summaryText(summary) : "AI usage: no reading";
  const state = percent === null ? "none" : summary?.stale ? "stale" : "live";
  const age = summary?.ageMinutes ?? null;
  return (
    <button type="button" className="bar-slot bar-ai-reading" aria-label={description} title={description}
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
      {state === "stale" && age !== null && <span className="bar-ai-age" aria-hidden="true">{ageText(age)}</span>}
    </button>
  );
}
