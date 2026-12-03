import { useEffect, useId, useState } from "react";
import Dialog from "../app/Dialog";
import { Icon } from "../app/icons";
import { AppPicker, AppTile } from "../runtime/TargetFields";
import type { Platform } from "../runtime/types";
import { workspace, type AppRule, type InstalledApp, type RuleChange } from "../workspace/api";
import { installedApps } from "../workspace/apps";
import { appIdText } from "../workspace/profile";
import ManualId from "./ManualId";
import {
  CONSEQUENCES,
  PLACEMENT,
  RULE_NAMES,
  SHORT_RULE_NAMES,
  bundleIdForName,
  catalogBundleName,
  ruleForApp,
  ruleIdText,
  rowForApp,
  rowForRule,
  type RuleKind,
  type RuleRow,
} from "./ruleModel";

/** What Add rule offers: Use Workspace layout is the same as no rule. */
const ADD_HINTS: Record<RuleKind, string> = {
  float: "Stays in its Workspace, where you put it.",
  exclude: "Nimble never moves, sizes or hides it.",
};

const MANUAL_LABEL: Record<Platform, string> = {
  macos: "Can’t find it? Enter its bundle ID or name",
  windows: "Can’t find it? Enter its program or app ID",
  linux: "Can’t find it? Enter its desktop entry ID or window class",
};

interface Picked {
  label: string;
  ids: AppRule[];
  bundleId?: string;
}

/** Picks an app, then Float or Exclude, and adds the rule. An app that already has a rule opens that rule instead. */
export default function AddRuleDialog({ platform, rows, lookupBundleNames, saving, error, managing, isolated, shortName, onSave, onClose, onExisting }: {
  platform: Platform;
  rows: RuleRow[];
  lookupBundleNames: (ids: string[]) => Promise<Map<string, string>>;
  saving: boolean;
  error: string | null;
  /** Whether Nimble is managing windows now. */
  managing: boolean;
  /** Whether inactive Workspaces park their windows now. */
  isolated: boolean;
  shortName: (row: RuleRow | undefined) => string;
  onSave: (change: RuleChange) => void;
  onClose: () => void;
  onExisting: (row: RuleRow) => void;
}) {
  const ids = useId();
  const [last, setLast] = useState<InstalledApp | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [choice, setChoice] = useState<RuleKind | null>(null);
  const [manual, setManual] = useState(false);
  useEffect(() => {
    let current = true;
    workspace({ kind: "lastApp" }).then((app) => current && setLast(app)).catch(() => {});
    return () => {
      current = false;
    };
  }, []);

  const bundleId = picked?.bundleId;
  useEffect(() => {
    if (!bundleId) return;
    let current = true;
    void installedApps()
      .then(async (apps) => catalogBundleName(bundleId, apps) ?? (await lookupBundleNames([bundleId])).get(bundleId))
      .then((name) => {
        if (current) setPicked((previous) => previous?.bundleId === bundleId
          ? { label: name ?? previous.label, ids: previous.ids }
          : previous);
      });
    return () => {
      current = false;
    };
  }, [bundleId, lookupBundleNames]);

  const pickApp = (app: InstalledApp) => {
    const existing = rowForApp(rows, platform, app);
    if (existing) onExisting(existing);
    else setPicked({ label: app.name, ids: [ruleForApp(app.app)] });
  };
  const pickRule = (rule: AppRule) => {
    const existing = rowForRule(rows, rule);
    if (existing) onExisting(existing);
    else setPicked({
      label: ruleIdText(rule).replace(/^(name|class): /, ""),
      ids: [rule],
      bundleId: bundleIdForName(rule, platform),
    });
  };
  const lastRow = last ? rowForApp(rows, platform, last) : undefined;

  if (!picked) {
    return (
      <Dialog title="Add rule" eyebrow="App rules" onClose={onClose} className="ar-dialog"
        footer={<button type="button" className="btn ghost" onClick={onClose}>Cancel</button>}>
        <div className="dlg-body ar-add">
          {last && (
            <section className="ar-last" aria-label="The app you used last">
              <AppTile name={last.name} size={32} />
              <span className="ar-name">
                <strong>{last.name}</strong>
                <small>The app you used last · <span className="mono">{appIdText(last.app)}</span>{lastRow && ` · ${shortName(lastRow)}`}</small>
              </span>
              <button type="button" className="btn ink" onClick={() => pickApp(last)}>Choose {last.name}</button>
            </section>
          )}
          <h3>{last ? "Or search installed apps" : "Search installed apps"}</h3>
          <AppPicker platform={platform} title="Installed apps" manualEntry={false} searchLabel="Search installed apps"
            note={(app) => shortName(rowForApp(rows, platform, app))}
            onClose={onClose} onPick={(name, app) => pickApp({ name, app })} />
          <button type="button" className="link-btn" aria-expanded={manual} onClick={() => setManual(!manual)}>{MANUAL_LABEL[platform]}</button>
          {manual && <ManualId platform={platform} label="ID or name" action="Choose" onAdd={pickRule} />}
        </div>
      </Dialog>
    );
  }

  const add = () => {
    if (choice) onSave({ label: picked.label, apps: picked.ids, rule: PLACEMENT[choice] });
  };
  return (
    <Dialog title={`Rule for ${picked.label}`} eyebrow="Add rule" onClose={() => { if (!saving) onClose(); }} scrimCloses={!saving} className="ar-dialog"
      footer={<>
        <span className="ws-muted ar-applies">Applies within a second.{managing ? "" : " No window moves until management is on."}</span>
        <button type="button" className="btn" disabled={saving} onClick={() => setPicked(null)}>Back</button>
        <button type="button" className="btn ghost" disabled={saving} onClick={onClose}>Cancel</button>
        <button type="button" className="btn ink" disabled={saving || !choice || !!bundleId} onClick={add}>{saving ? "Saving…" : "Add rule"}</button>
      </>}>
      <div className="dlg-body ar-add">
        <p className="ws-muted mono">{picked.ids.map(ruleIdText).join(" · ")}</p>
        <fieldset className="ar-cards">
          <legend>What should Nimble do with {picked.label}?</legend>
          {(["float", "exclude"] as const).map((option) => (
            <label key={option} className={`ar-card${choice === option ? " on" : ""}`}>
              <input type="radio" name={`${ids}-rule`} value={option} checked={choice === option} data-autofocus={option === "float" || undefined}
                onChange={() => setChoice(option)} />
              <Icon name={option} />
              <span><strong>{RULE_NAMES[option]}</strong><small>{ADD_HINTS[option]}</small></span>
            </label>
          ))}
        </fieldset>
        {choice === "exclude" && isolated && (
          <p className="ar-note"><Icon name="info" />If {picked.label} has windows parked on a hidden Workspace, Nimble brings them back into view first. The rule shows Releasing until they’re back.</p>
        )}
        {error && <p className="msg bad" role="alert">{error}</p>}
        <details className="ar-means">
          <summary>What each rule means</summary>
          <table>
            <thead><tr><th scope="col"><span className="ws-announcement">Effect</span></th>
              {(["layout", "float", "exclude"] as const).map((option) => <th key={option} scope="col" className={choice === option ? "on" : undefined}>{RULE_NAMES[option]}</th>)}
            </tr></thead>
            <tbody>{CONSEQUENCES.map((row) => (
              <tr key={row.label}>
                <th scope="row">{row.label}</th>
                {(["layout", "float", "exclude"] as const).map((option) => {
                  const [yes, word] = row.cells[option];
                  return <td key={option} className={`${yes ? "yes" : "no"}${choice === option ? " on" : ""}`}><Icon name={yes ? "check" : "x"} />{word}</td>;
                })}
              </tr>
            ))}</tbody>
          </table>
          <p className="ws-muted">{SHORT_RULE_NAMES.exclude} takes priority over {SHORT_RULE_NAMES.float} and saved Bench placements.</p>
        </details>
      </div>
    </Dialog>
  );
}
