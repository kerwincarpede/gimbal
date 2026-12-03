import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Segmented } from "../app/controls";
import { Icon } from "../app/icons";
import { hereName } from "../app/platform";
import { AppPicker, AppTile } from "../runtime/TargetFields";
import type { Platform } from "../runtime/types";
import type { InstalledApp, PendingExclusionRelease, RuleChange } from "../workspace/api";
import { useInstalledApps } from "../workspace/apps";
import AddRuleDialog from "./AddRuleDialog";
import ManualId from "./ManualId";
import type { AppRulesState } from "./useAppRules";
import { useRuleNames } from "./useRuleNames";
import type { ManagementStatus } from "./api";
import {
  PLACEMENT,
  RULE_HINTS,
  RULE_NAMES,
  filterRows,
  joinNames,
  otherPlatformRules,
  pendingFor,
  ruleIdText,
  rowName,
  sameRule,
  type RuleChoice,
  type RuleFilter,
  type RuleRow,
} from "./ruleModel";


const SHORT_NAMES: Record<RuleChoice, string> = { layout: "No rule", float: "Floats", exclude: "Excluded" };

/** What a platform's rules match, for the line under the list. */
const MATCHES: Record<Platform, string> = {
  macos: "Rules match this Mac’s bundle IDs or app names.",
  windows: "Rules match this PC’s programs or app IDs.",
  linux: "Rules match this computer’s desktop entry IDs or window classes.",
};

function plural(count: number, one: string, many = `${one}s`) {
  return `${count} ${count === 1 ? one : many}`;
}

/** The rule's IDs without the label, which the backend ignores anyway. */
function bare(row: RuleRow) {
  return row.ids.map((id) => ({ ...id, label: undefined }));
}

/** Where a parked window of an excluded app stands, never claiming it free early. */
function Pending({ releases, busy, onRetry, onRecover }: {
  releases: PendingExclusionRelease[];
  busy: boolean;
  onRetry: () => void;
  onRecover: () => void;
}) {
  const blocked = releases.filter((release) => release.state === "blocked");
  if (blocked.length) {
    const reasons = [...new Set(blocked.map((release) => release.reason).filter(Boolean))].join(" ");
    return (
      <div className="ar-pending bad" role="alert">
        <Icon name="warn" />
        <span>
          <b>Not released yet</b> · {blocked.length === 1 ? "A window" : `${blocked.length} windows`} didn’t come back from {joinNames(blocked.map((release) => release.workspace))}.
          {reasons && ` ${reasons}`} The rule is saved; Nimble keeps managing {blocked.length === 1 ? "it" : "them"} until {blocked.length === 1 ? "it’s" : "they’re"} back.
        </span>
        <span className="ar-pending-actions">
          <button type="button" className="btn sm" disabled={busy} onClick={onRetry}>Try again</button>
          <button type="button" className="btn sm" disabled={busy} onClick={onRecover}>Bring all windows back</button>
        </span>
      </div>
    );
  }
  return (
    <p className="ar-pending" role="status">
      <span className="spin" aria-hidden="true" /><span className="ar-working">Working</span>
      <span><b>Releasing</b> · {plural(releases.length, "parked window")} {releases.length === 1 ? "is" : "are"} coming back into view first. Nimble still manages {releases.length === 1 ? "it" : "them"} until then.</span>
    </p>
  );
}

/** A row's rule, changed in place: three choices, its IDs, and Save. */
function RuleEditor({ row, platform, busy, onSave, onClose }: {
  row: RuleRow;
  platform: Platform;
  busy: boolean;
  onSave: (change: RuleChange) => void;
  onClose: () => void;
}) {
  const name = useId();
  const [choice, setChoice] = useState<RuleChoice>(row.kind);
  const others = row.ids.length > 1;
  const label = rowName(row);
  return (
    <div className="ar-editor" onKeyDown={(event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
    }}>
      <fieldset className="ar-choices">
        <legend>Rule for {label}</legend>
        {(["layout", "float", "exclude"] as const).map((option) => (
          <label key={option} className={`ar-choice${choice === option ? " on" : ""}`}>
            <input type="radio" name={name} value={option} checked={choice === option} autoFocus={choice === option}
              onChange={() => setChoice(option)} />
            <Icon name={option === "layout" ? "tiles" : option} />
            <span><strong>{RULE_NAMES[option]}</strong><small>{option === "layout" ? "Removes the rule. Tiles or Accordion, like any app." : RULE_HINTS[option]}</small></span>
          </label>
        ))}
      </fieldset>
      <div className="ar-editor-foot">
        <button type="button" className="btn ghost" disabled={busy} onClick={onClose}>Cancel</button>
        <button type="button" className="btn ink" disabled={busy || choice === row.kind}
          onClick={() => onSave({ label: row.label, apps: bare(row), rule: PLACEMENT[choice] })}>
          {choice === "layout" ? "Remove rule" : "Save"}
        </button>
      </div>
      <div className="ar-ids">
        <h4>IDs this rule covers</h4>
        <ul>
          {row.ids.map((id) => (
            <li key={ruleIdText(id)}>
              <code>{ruleIdText(id)}</code>
              {others && <button type="button" className="link-btn" disabled={busy} aria-label={`Remove ${ruleIdText(id)} from ${label}`}
                onClick={() => onSave({ label: row.label, apps: bare(row).filter((other) => !sameRule(other, id)), rule: PLACEMENT[row.kind], remove: [id] })}>Remove</button>}
            </li>
          ))}
        </ul>
        <ManualId platform={platform} label={`Add another ID to ${label}, such as a helper app`} action="Add ID"
          onAdd={(rule) => {
            if (!row.ids.some((id) => sameRule(id, rule))) onSave({ label: row.label, apps: [...bare(row), rule], rule: PLACEMENT[row.kind] });
          }} />
      </div>
    </div>
  );
}

/** The overlay app: one app that follows focus across Workspaces and displays. */
function OverlayCard({ overlay, platform, apps, disabled, onChange }: {
  overlay: string;
  platform: Platform;
  apps: InstalledApp[] | null;
  disabled: boolean;
  onChange: (app: string) => void;
}) {
  const [choosing, setChoosing] = useState(false);
  const known = apps?.find((app) => (app.app.kind === "bundleId" && app.app.id === overlay) || app.name.toLowerCase() === overlay.toLowerCase());
  const name = known?.name ?? overlay;
  const choose = (app: string) => {
    setChoosing(false);
    onChange(app);
  };
  return (
    <section className="ar-overlay" aria-label="Overlay app">
      {overlay ? <AppTile name={name} size={30} /> : <span className="ar-overlay-empty" aria-hidden="true" />}
      <div>
        <strong>{overlay ? `${name} follows focus` : "No overlay app"}</strong>
        <small>{overlay ? "Shows over whichever Workspace you’re in, on any display, and never takes focus." : "An overlay app shows over whichever Workspace you’re in and never takes focus, such as a dictation app."}</small>
      </div>
      <span className="ws-actions">
        <button type="button" className="btn sm" disabled={disabled} aria-expanded={choosing} onClick={() => setChoosing(!choosing)}>{overlay ? "Change app" : "Choose app"}</button>
        {overlay && <button type="button" className="btn sm" disabled={disabled} onClick={() => onChange("")}>Turn off</button>}
      </span>
      {choosing && !disabled && (
        <div className="ar-overlay-pick">
          {platform === "macos" && <AppPicker platform={platform} title="Choose the overlay app" manualEntry={false} onClose={() => setChoosing(false)}
            onPick={(_, app) => choose(app.kind === "bundleId" ? app.id : overlay)} />}
          <OverlayText platform={platform} onSet={choose} />
        </div>
      )}
    </section>
  );
}

function OverlayText({ platform, onSet }: { platform: Platform; onSet: (app: string) => void }) {
  const [text, setText] = useState("");
  return (
    <div className="ar-manual">
      <label className="ws-field">
        <span>{platform === "macos" ? "Or enter its name or bundle ID" : "The app’s name or bundle ID on your Mac"}</span>
        <input className="mono" value={text} autoComplete="off" spellCheck={false} onChange={(event) => setText(event.currentTarget.value)} />
      </label>
      <button type="button" className="btn" disabled={!text.trim()} onClick={() => onSet(text.trim())}>Use this app</button>
    </div>
  );
}

/** App rules: which apps float, which Nimble leaves alone, and the overlay app. */
export default function AppRulesPanel({ state, platform, overlay, status, saveStatus, editable, busy, onOverlay, onRecover, onRetry, onCode }: {
  state: AppRulesState;
  platform: Platform;
  overlay: string;
  status: ManagementStatus;
  saveStatus: ReactNode;
  /** Whether the Workspaces files can be saved, for the overlay app. */
  editable: boolean;
  busy: boolean;
  onOverlay: (app: string) => void;
  onRecover: () => void;
  /** Tries a blocked release again now. */
  onRetry: () => void;
  onCode: () => void;
}) {
  const { rules, error, saving, save, reload } = state;
  const apps = useInstalledApps();
  const [filter, setFilter] = useState<RuleFilter>("all");
  const [text, setText] = useState("");
  const [open, setOpen] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  // The row whose rule button takes focus after a save or a close; empty means Add rule.
  const focusLabel = useRef<string | null>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const filterField = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const { rows, lookup } = useRuleNames(rules, platform, apps);
  const shown = filterRows(rows, text, filter);
  const releases = status.pendingExclusionReleases ?? rules?.pendingReleases ?? [];
  // Releases no visible row shows, such as under a filter, still need a notice.
  const listed = new Set(shown.filter((row) => row.kind === "exclude").flatMap((row) => pendingFor(row, releases)));
  const unlisted = releases.filter((release) => !listed.has(release));
  const locked = !rules || !!rules.problem || saving;

  // After a save, keep focus on the row's rule button, or on Add rule when the row is gone.
  useEffect(() => {
    const label = focusLabel.current;
    if (label === null || saving || adding) return;
    const button = [...(list.current?.querySelectorAll<HTMLButtonElement>("[data-rule]") ?? [])]
      .find((element) => element.dataset.rule === label.toLowerCase());
    (button ?? addButton.current)?.focus();
    focusLabel.current = null;
  }, [open, saving, rules, adding]);

  const change = async (rule: RuleChange, message: string) => {
    focusLabel.current = rule.label ?? "";
    if (await save(rule)) {
      setOpen(null);
      setAnnouncement(message);
      return true;
    }
    focusLabel.current = null;
    return false;
  };
  const describe = (rule: RuleChange, name = rule.label ?? "The app") => {
    return rule.rule === "useWorkspaceLayout" ? `Removed the rule for ${name}. It uses the Workspace layout.`
      : `${name}: ${rule.rule === "floatOnWorkspace" ? RULE_NAMES.float : RULE_NAMES.exclude}.`;
  };
  const counts = { all: rows.length, float: rows.filter((row) => row.kind === "float").length, exclude: rows.filter((row) => row.kind === "exclude").length };
  const others = rules ? otherPlatformRules(rules, platform) : 0;
  const addRule = <button ref={addButton} type="button" className="btn ink" disabled={locked} onClick={() => {
    if (!rows.length) {
      setFilter("all");
      setText("");
    }
    setAdding(true);
  }}><Icon name="plus" />Add rule</button>;

  return (
    <div className="ar">
      <header className="ws-inspector-head">
        <div>
          <h2 id="ws-rules-title" tabIndex={-1}>App rules</h2>
          {saveStatus}
          {rows.length > 0 && <p className="ws-muted">{plural(rows.length, "rule")} on {hereName(platform)}. Apps without a rule use the Workspace layout.</p>}
        </div>
        {rows.length > 0 && <span className="ws-actions">{addRule}</span>}
      </header>
      <div className="ws-announcement" role="status">{announcement}</div>
      {error && <div className="notice bad" role="alert">
        <Icon name="warn" /><div>{error} <button type="button" className="btn" onClick={() => void reload()}>Reload</button></div>
      </div>}
      {rules?.problem && <div className="notice bad" role="alert">
        <Icon name="warn" /><div>{rules.problem} <button type="button" className="ws-link" onClick={onCode}>Open tiling.toml</button></div>
      </div>}
      {rules && rules.problems.length > 0 && (
        <div className="notice warn" role="status">
          <Icon name="warn" />
          <div>
            <strong>{rules.problems.length === 1 ? "A rule in tiling.toml matches nothing" : `${rules.problems.length} rules in tiling.toml match nothing`}</strong>
            <ul className="ws-links">{rules.problems.map((problem) => <li key={problem}>{problem}</li>)}</ul>
            <button type="button" className="ws-link" onClick={onCode}>Open tiling.toml</button>
          </div>
        </div>
      )}
      <OverlayCard overlay={overlay} platform={platform} apps={apps} disabled={!editable} onChange={onOverlay} />
      {!rules && !error && <p role="status">Loading app rules…</p>}
      {rules && (
        <>
          {rows.length > 0 && <div className="ar-filters">
            <label className="search ar-search">
              <Icon name="search" />
              <input ref={filterField} type="search" aria-label="Filter rules" placeholder="Filter rules" value={text} onChange={(event) => setText(event.currentTarget.value)} />
            </label>
            <Segmented label="Show rules" size="sm" value={filter} onChange={setFilter} options={[
              { value: "all", label: `All ${counts.all}` },
              { value: "float", label: `Float ${counts.float}` },
              { value: "exclude", label: `Exclude ${counts.exclude}` },
            ]} />
          </div>}
          {unlisted.length > 0 && <Pending releases={unlisted} busy={busy} onRecover={onRecover} onRetry={onRetry} />}
          {rows.length === 0 ? (
            <div className="ws-card ar-empty">
              <header className="ws-card-head">
                <h3>No app rules yet</h3>
                {addRule}
              </header>
              <p>Every app uses its Workspace’s layout.</p>
            </div>
          ) : shown.length === 0 ? (
            <div className="ws-card ar-empty">
              <p>No rules match.</p>
              <button type="button" className="btn" onClick={() => {
                setText("");
                setFilter("all");
                filterField.current?.focus();
              }}>Clear filter</button>
            </div>
          ) : (
            <ul ref={list} className="ar-list" aria-label="App rules">
              {shown.map((row) => {
                const pending = row.kind === "exclude" ? pendingFor(row, releases) : [];
                const editing = open === row.key;
                const label = rowName(row);
                return (
                  <li key={row.key} className={`ar-row ${row.kind}`}>
                    <div className="ar-line">
                      <AppTile name={label} size={30} />
                      <span className="ar-name">
                        <strong>{label}</strong>
                        <small className="mono">{row.ids.map(ruleIdText).join(" · ")}</small>
                      </span>
                      <button type="button" className="ar-rule" data-rule={row.label.toLowerCase()} aria-expanded={editing} disabled={locked && !editing}
                        aria-label={`${label}: ${RULE_NAMES[row.kind]}. Change rule`}
                        onClick={() => setOpen(editing ? null : row.key)}>
                        <Icon name={row.kind} />{RULE_NAMES[row.kind]}<Icon name="chev" className="ar-down" />
                      </button>
                    </div>
                    {pending.length > 0 && <Pending releases={pending} busy={busy} onRecover={onRecover} onRetry={onRetry} />}
                    {editing && <RuleEditor row={row} platform={platform} busy={saving}
                      onSave={(rule) => void change(rule, describe(rule, label))}
                      onClose={() => {
                        focusLabel.current = row.label;
                        setOpen(null);
                      }} />}
                  </li>
                );
              })}
            </ul>
          )}
          <p className="ws-muted ar-foot">
            {MATCHES[platform]} Rules for other computers’ apps in the same file are kept and shown when you use Nimble there.
            {others > 0 && ` ${plural(others, "rule")} here ${others === 1 ? "is" : "are"} for another computer.`}
          </p>
          <dl className="ar-legend">
            {(["layout", "float", "exclude"] as const).map((option) => (
              <div key={option}><dt><Icon name={option === "layout" ? "tiles" : option} />{RULE_NAMES[option]}</dt><dd>{RULE_HINTS[option]}</dd></div>
            ))}
          </dl>
        </>
      )}
      {adding && rules && (
        <AddRuleDialog platform={platform} rows={rows} lookupBundleNames={lookup} saving={saving} error={error} managing={status.ownership === "manager" && !status.paused}
          isolated={status.workspaceMode === "isolated"} shortName={(row) => (row ? SHORT_NAMES[row.kind] : SHORT_NAMES.layout)}
          onClose={() => setAdding(false)}
          onExisting={(row) => {
            setAdding(false);
            setFilter("all");
            setText("");
            setOpen(row.key);
            setAnnouncement(`${rowName(row)} already has a rule: ${RULE_NAMES[row.kind]}. Change it here.`);
          }}
          onSave={async (rule) => {
            if (await change(rule, describe(rule))) setAdding(false);
          }} />
      )}
    </div>
  );
}
