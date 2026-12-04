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
    <AiDisplayContext value={usage?.display ?? "lowest"}>
      <AiSummaryContext value={usage?.summary ?? null}>
        <AiUsagePanelContext value={usage}>{children}</AiUsagePanelContext>
      </AiSummaryContext>
    </AiDisplayContext>
  );
}

/** Marks for the providers people use most; any other provider gets a monogram. */
const MARKS: Record<string, ReactNode> = {
  claude: <path d="M8 1.5v13M1.5 8h13M3.4 3.4l9.2 9.2M12.6 3.4l-9.2 9.2" />,
  codex: <path d="M8 1.8 13.4 5v6L8 14.2 2.6 11V5zM5.5 6.5 7.5 8l-2 1.5M8.5 10h2.5" />,
  gemini: <path d="M8 1.5C8.6 5.2 10.8 7.4 14.5 8 10.8 8.6 8.6 10.8 8 14.5 7.4 10.8 5.2 8.6 1.5 8 5.2 7.4 7.4 5.2 8 1.5z" />,
};

function ProviderMark({ balance }: { balance: AiBalance }) {
  const mark = MARKS[balance.id];
  return mark ? (
    <svg className="bar-ai-mark" viewBox="0 0 16 16" aria-hidden="true">{mark}</svg>
  ) : (
    <span className="bar-ai-mark bar-ai-monogram" aria-hidden="true">{balance.name.trim().charAt(0).toUpperCase() || "?"}</span>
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
            <ProviderMark balance={balance} />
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
