import { useContext, type MouseEventHandler, type ReactNode } from "react";
import type { AiBalance } from "./api";
import { ageText, balanceText, summaryText } from "./format";
import { AiDisplayContext, AiSummaryContext, AiUsagePanelContext, useAiUsage } from "./useAiUsage";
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

/** Compact provider marks for the bar's By provider display. */
const MARKS: Record<string, ReactNode> = {
  claude: <path d="M8 1.5v13M1.5 8h13M3.4 3.4l9.2 9.2M12.6 3.4l-9.2 9.2" />,
  codex: <path d="M8 1.8 13.4 5v6L8 14.2 2.6 11V5zM5.5 6.5 7.5 8l-2 1.5M8.5 10h2.5" />,
  copilot: <path d="M2 7V5a2 2 0 0 1 2-2h2l2 1 2-1h2a2 2 0 0 1 2 2v2l-2 2H9L8 8 7 9H4zM3 10v1l3 2h4l3-2v-1M5 6h1m4 0h1" />,
  antigravity: <path d="M2 13 7 3h2l5 10M5 10a4 4 0 0 1 6 0" />,
};

export function ProviderMark({ id, name }: { id: string; name: string }) {
  const mark = MARKS[id];
  return mark ? (
    <svg className="bar-ai-mark" viewBox="0 0 16 16" aria-hidden="true">{mark}</svg>
  ) : (
    <span className="bar-ai-mark bar-ai-monogram" aria-hidden="true">{name.trim().charAt(0).toUpperCase() || "?"}</span>
  );
}

/** Each provider's mark and lowest balance, in provider-id order, as one control. */
function ProviderBalances({ balances, expanded, onClick }: {
  balances: AiBalance[];
  expanded: boolean;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  const description = `AI usage: ${balances.map(balanceText).join("; ")}`;
  return (
    <button type="button" className="bar-slot bar-ai-reading bar-ai-providers" aria-label={description} title={description}
      aria-haspopup="dialog" aria-expanded={expanded} data-panel-trigger onClick={onClick}>
      {balances.map((balance) => {
        const state = balance.percent === null ? "none" : balance.stale ? "stale" : "live";
        return (
          <span key={balance.id} className="bar-ai-provider-balance" data-provider={balance.id} data-state={state} data-tone={balance.tone}>
            <ProviderMark id={balance.id} name={balance.name} />
            <span className="bar-ai-value" aria-hidden="true">{balance.percent === null ? "—" : `${balance.percent}%`}</span>
            {state === "stale" && balance.ageMinutes !== null && <span className="bar-ai-age" aria-hidden="true">{ageText(balance.ageMinutes)}</span>}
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
