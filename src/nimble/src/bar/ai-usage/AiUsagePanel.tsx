import { useContext, useState } from "react";
import { barOpenPage } from "../api";
import { aiUsageRefresh, type AiLimit, type AiProvider, type AiSummary } from "./api";
import { ageText, checkedText, resetsText, warningText } from "./format";
import { AiUsagePanelContext } from "./useAiUsage";

function LimitBar({ limit, stale }: { limit: AiLimit; stale: boolean }) {
  const reset = resetsText(limit.resetsInMinutes);
  const label = `${limit.name}: ${limit.remaining}% left${limit.behind ? `, ${limit.behind}% behind pace` : ""}`;
  return (
    <li className="bar-ai-limit" data-tone={limit.tone} data-stale={stale || undefined}>
      <div className="bar-ai-limit-head">
        <span className="bar-ai-limit-name">{limit.name}</span>
        <strong>{limit.remaining}%</strong>
        {reset && <span className="bar-ai-reset">{reset}</span>}
      </div>
      <div className="bar-ai-meter" role="img" aria-label={label}>
        <span className="bar-ai-fill" style={{ inlineSize: `${limit.remaining}%` }} />
        {limit.pace !== null && <span className="bar-ai-pace" data-testid="pace" style={{ insetInlineStart: `${limit.pace}%` }} />}
      </div>
    </li>
  );
}

function Provider({ provider }: { provider: AiProvider }) {
  const stale = provider.status === "stale";
  return (
    <section className="bar-ai-provider" aria-label={provider.name} data-status={provider.status}>
      <header className="bar-ai-provider-head">
        <h3>{provider.name}</h3>
        {provider.detail && <span>{provider.detail}</span>}
        {stale && <span className="bar-ai-stale">{checkedText(provider.ageMinutes)}</span>}
      </header>
      {provider.status === "none" ? (
        <p className="bar-ai-empty">No reading{provider.message ? `. ${provider.message}` : ""}</p>
      ) : (
        <>
          <ul className="bar-ai-limits">
            {provider.limits.map((limit, index) => <LimitBar key={`${limit.name}:${index}`} limit={limit} stale={stale} />)}
          </ul>
          {provider.warning && <p className="bar-ai-warning" role="status">{warningText(provider.warning)}</p>}
          {provider.message && <p className="bar-ai-note">{provider.message}</p>}
        </>
      )}
    </section>
  );
}

function Lowest({ summary }: { summary: AiSummary }) {
  if (summary.percent === null) {
    return (
      <section className="bar-ai-lowest" aria-label="Lowest balance" data-state="none">
        <h3>Lowest balance</h3>
        <strong>—</strong>
        <span>No reading</span>
      </section>
    );
  }
  const who = summary.stale && summary.ageMinutes !== null
    ? `${ageText(summary.ageMinutes)} old`
    : [summary.provider, summary.limit].filter(Boolean).join(" · ");
  return (
    <section className="bar-ai-lowest" aria-label="Lowest balance" data-tone={summary.tone} data-state={summary.stale ? "stale" : "live"}>
      <h3>Lowest balance</h3>
      <strong>{summary.percent}%</strong>
      <span>{who}</span>
    </section>
  );
}

/** The panel's footer: where the file is and Refresh. Refresh is the only thing here that runs a command. */
function Footer() {
  const usage = useContext(AiUsagePanelContext);
  const [failure, setFailure] = useState<string | null>(null);
  const refresh = usage?.refresh;
  const run = () => {
    setFailure(null);
    void aiUsageRefresh().catch((error: unknown) => setFailure(String(error)));
  };
  const openPage = () => {
    setFailure(null);
    void barOpenPage().catch((error: unknown) => setFailure(String(error)));
  };
  const configured = refresh?.configured ?? false;
  const problem = failure ?? refresh?.error ?? null;
  return (
    <footer className="bar-ai-footer">
      {usage?.path && <code className="bar-ai-path" title={usage.path}>{usage.path}</code>}
      <div className="bar-ai-actions">
        <button type="button" className="bar-ai-refresh" disabled={!configured || refresh?.running}
          onClick={run}>{refresh?.running ? "Refreshing…" : "Refresh"}</button>
      </div>
      {!configured && <p className="bar-ai-note">Set a refresh command on the{" "}
        <button type="button" className="bar-ai-link" onClick={openPage}>Bar page</button>.</p>}
      {problem && <p className="bar-ai-error" role="alert">{problem}</p>}
    </footer>
  );
}

/** Lists each provider's limits from the last pushed state. Opening it reads nothing. */
export function AiUsagePanel() {
  const usage = useContext(AiUsagePanelContext);
  if (!usage) return null;
  const providers = usage.providers ?? [];
  return (
    <div className="bar-ai-panel">
      <Lowest summary={usage.summary} />
      {providers.length === 0 ? (
        <p className="bar-ai-empty">No AI usage file yet. Your script writes it.</p>
      ) : (
        providers.map((provider) => <Provider key={provider.id} provider={provider} />)
      )}
      <Footer />
    </div>
  );
}
