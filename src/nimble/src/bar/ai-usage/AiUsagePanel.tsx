import { useContext, useState, type CSSProperties } from "react";
import { barOpenPage } from "../api";
import { PanelHeader, RefreshGlyph } from "../panels/PanelHeader";
import { aiUsageRefresh, type AiLimit, type AiProvider, type AiRefresh } from "./api";
import { checkedText, limitName, providerRank, resetsInText, warningText } from "./format";
import { AiUsagePanelContext } from "./useAiUsage";
import { ProviderMark } from "./AiUsageWidget";
import "./ai-usage-panel.css";

function LimitRow({ limit, index }: { limit: AiLimit; index: number }) {
  const reset = resetsInText(limit.resetsInMinutes);
  const name = limit.group ? `${limit.group} · ${limit.name}` : limit.name;
  const { main, window } = limitName(limit.name, limit.group);
  const label = `${name}: ${limit.remaining}% left${limit.behind ? `, ${limit.behind}% behind pace` : ""}`;
  return (
    <li className="bar-ai-limit" data-tone={limit.tone}>
      <span className="bar-ai-limit-name" title={name}>{main}{window && <em>{window}</em>}</span>
      <div className="bar-ai-meter" role="img" aria-label={label}>
        <span className="bar-ai-fill" style={{ inlineSize: `${limit.remaining}%`, "--i": index } as CSSProperties} />
        {limit.pace !== null && <span className="bar-ai-pace" data-testid="pace" style={{ insetInlineStart: `${limit.pace}%` }} />}
      </div>
      <strong>{limit.remaining}%</strong>
      <span className="bar-ai-reset">{reset}</span>
    </li>
  );
}

function Provider({ provider, first }: { provider: AiProvider; first: number }) {
  const stale = provider.status === "stale";
  const resets = provider.resets;
  return (
    <section className="bar-ai-provider" aria-label={provider.name} data-status={provider.status}>
      <header className="bar-ai-provider-head">
        <span className="bar-ai-tile"><ProviderMark id={provider.id} name={provider.name} /></span>
        <h3>{provider.name}</h3>
        {provider.detail && <span className="bar-ai-plan">{provider.detail}</span>}
        {stale && <span className="bar-ai-stale" title={checkedText(provider.ageMinutes)}>Stale</span>}
        {resets != null && (
          <span className="bar-ai-resets" data-available={resets > 0 || undefined} title="Limit resets you can use now">
            <RefreshGlyph />{resets > 0 ? `${resets} ${resets === 1 ? "reset" : "resets"} available` : "No resets"}
          </span>
        )}
      </header>
      {provider.status === "none" ? (
        <p className="bar-ai-empty">No reading{provider.message ? `. ${provider.message}` : ""}</p>
      ) : (
        <>
          <ul className="bar-ai-limits">
            {provider.limits.flatMap((limit, index) => {
              const row = <LimitRow key={`${limit.name}:${index}`} limit={limit} index={first + index} />;
              const group = limit.group;
              return group && group !== provider.limits[index - 1]?.group
                ? [<li key={`group:${group}:${index}`} className="bar-ai-group">{group}</li>, row]
                : [row];
            })}
          </ul>
          {provider.warning && <p className="bar-ai-warning" role="status">{warningText(provider.warning)}</p>}
          {provider.message && <p className="bar-ai-note">{provider.message}</p>}
        </>
      )}
    </section>
  );
}

/** The Refresh button, or how to add providers, and why a request failed. */
function useRefresh() {
  const [failure, setFailure] = useState<string | null>(null);
  return {
    failure,
    refresh: () => {
      setFailure(null);
      void aiUsageRefresh().catch((error: unknown) => setFailure(String(error)));
    },
    openPage: () => {
      setFailure(null);
      void barOpenPage().catch((error: unknown) => setFailure(String(error)));
    },
  };
}

/** Shows the shared provider checks for the open panel. */
export function AiUsagePanel() {
  const usage = useContext(AiUsagePanelContext);
  const { failure, refresh, openPage } = useRefresh();
  if (!usage) return null;
  const { configured, running }: AiRefresh = usage.refresh;
  const providers = [...(usage.providers ?? [])].sort((a, b) => providerRank(a.id) - providerRank(b.id));
  const ages = providers.flatMap((provider) => provider.ageMinutes === null ? [] : [provider.ageMinutes]);
  const shown = providers.some((provider) => provider.limits.length > 0);
  // Each limit's place in the panel, so its bar grows after the one above.
  const firsts = providers.map((_, at) => providers.slice(0, at).reduce((count, other) => count + other.limits.length, 0));
  return (
    <>
      <PanelHeader title="AI usage" subtitle={ages.length > 0 ? checkedText(Math.min(...ages)) : undefined}>
        {configured && (
          <button type="button" className="bar-btn" disabled={running} onClick={refresh}>
            <RefreshGlyph />{running ? "Checking…" : "Refresh"}
          </button>
        )}
      </PanelHeader>
      {shown && (
        <div className="bar-ai-columns bar-panel-caps" aria-hidden="true">
          <span>Limit</span><span /><span>Left</span><span>Resets in</span>
        </div>
      )}
      <div className="bar-ai-providers-list">
        {providers.map((provider, at) => <Provider key={provider.id} provider={provider} first={firsts[at]} />)}
      </div>
      {shown && <div className="bar-ai-legend"><i />Even use until the reset</div>}
      {!configured && (
        <p className="bar-ai-note">Add providers to check on the{" "}
          <button type="button" className="bar-ai-link" onClick={openPage}>Bar page</button>.</p>
      )}
      {failure && <p className="bar-ai-error" role="alert">{failure}</p>}
    </>
  );
}
