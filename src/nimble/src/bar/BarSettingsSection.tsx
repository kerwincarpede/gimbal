import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState, useSyncExternalStore } from "react";
import FileText from "../app/FileText";
import { Segmented, Switch, type SegmentOption } from "../app/controls";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { saveSetting, setting, subscribeSettings } from "../runtime/settingStore";
import { barSettings, type BarDisplayStatus, type BarSettingsRequest, type BarSettingsStatus } from "./api";
import type { AiDisplay } from "./ai-usage/api";
import { arrangeWidgets, moveWidget, setWidgetEnabled } from "./widgets";

const AI_DISPLAYS: SegmentOption<AiDisplay>[] = [
  { value: "lowest", label: "Lowest balance" },
  { value: "byProvider", label: "By provider" },
];

type DisplayChange = NonNullable<BarSettingsRequest["display"]>;

const LAYOUTS: SegmentOption<BarDisplayStatus["layout"]>[] = [
  { value: "auto", label: "Default" },
  { value: "wings", label: "Three wings" },
  { value: "centre-wing", label: "Centre wing" },
  { value: "full", label: "Full bar" },
  { value: "rail-left", label: "Left rail" },
  { value: "rail-right", label: "Right rail" },
];

function DisplayChoices({ display, disabled, onChange }: { display: BarDisplayStatus; disabled: boolean; onChange: (change: DisplayChange) => void }) {
  const choices = arrangeWidgets(display.widgets);
  return (
    <section className="set-group" aria-label={`${display.name} bar`}>
      <div className="set-row">
        <div>
          <b>{display.name}</b>
          <p>{display.notched ? "Three wings by default, around the camera." : "A full bar by default."}</p>
        </div>
        <Segmented<BarDisplayStatus["layout"]>
          label={`${display.name} layout`}
          size="sm"
          options={LAYOUTS}
          value={display.layout}
          onChange={(layout) => onChange({ id: display.id, layout })}
        />
      </div>
      {choices.map((widget, index) => (
        <div className="set-row" key={widget.id}>
          <div><b>{widget.label}</b></div>
          <div className="row-actions">
            <button type="button" className="btn sm" disabled={disabled || index === 0} aria-label={`Move ${widget.label} earlier on ${display.name}`}
              onClick={() => onChange({ id: display.id, widgets: moveWidget(choices, widget.id, -1) })}>Up</button>
            <button type="button" className="btn sm" disabled={disabled || index === choices.length - 1} aria-label={`Move ${widget.label} later on ${display.name}`}
              onClick={() => onChange({ id: display.id, widgets: moveWidget(choices, widget.id, 1) })}>Down</button>
            <Switch label={`Show ${widget.label} on ${display.name}`} checked={widget.enabled} disabled={disabled}
              onChange={(enabled) => onChange({ id: display.id, widgets: setWidgetEnabled(choices, widget.id, enabled) })} />
          </div>
        </div>
      ))}
    </section>
  );
}

/** The saved `aiUsage` table, kept whole so other keys in it survive a save. */
function aiUsageSettings(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value) ? { ...value } : {};
}

/** The command the AI usage panel's Refresh runs. Your own script writes the usage file. */
function RefreshCommandRow() {
  const stored = useSyncExternalStore(subscribeSettings, () => setting("aiUsage"));
  const saved = aiUsageSettings(stored).refreshCommand;
  const command = typeof saved === "string" ? saved : "";
  const display: AiDisplay = aiUsageSettings(stored).display === "byProvider" ? "byProvider" : "lowest";
  const [draft, setDraft] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const commit = () => {
    if (draft === null) return;
    const next = draft.trim();
    setDraft(null);
    if (next === command) return;
    setProblem(null);
    saveSetting("aiUsage", { ...aiUsageSettings(stored), refreshCommand: next || undefined })
      .catch((error: unknown) => setProblem(String(error)));
  };
  const changeDisplay = (next: AiDisplay) => {
    setProblem(null);
    saveSetting("aiUsage", { ...aiUsageSettings(stored), display: next === "lowest" ? undefined : next })
      .catch((error: unknown) => setProblem(String(error)));
  };
  return (
    <section className="set-group" aria-label="AI usage">
      <div className="set-row">
        <div>
          <b>AI usage display</b>
          <p>{display === "byProvider" ? "Each provider's mark and its lowest remaining balance." : "One ring with the lowest balance across your providers."}</p>
        </div>
        <Segmented<AiDisplay> label="AI usage display" size="sm" options={AI_DISPLAYS} value={display} onChange={changeDisplay} />
      </div>
      <div className="set-row">
        <div>
          <b><label htmlFor="ai-usage-refresh">AI usage refresh command</label></b>
          <p>Run by Refresh in the AI usage panel, through your shell. Your script writes <code>~/.config/nimble/widgets/ai-usage.json</code>; Nimble never fetches quotas itself.</p>
        </div>
        <input id="ai-usage-refresh" type="text" className="mono" value={draft ?? command} autoComplete="off" spellCheck={false}
          placeholder="~/bin/ai-usage --write"
          onChange={(event) => setDraft(event.currentTarget.value)} onBlur={commit}
          onKeyDown={(event) => { if (event.key === "Enter") commit(); }} />
      </div>
      {problem && <p className="msg bad" role="alert"><FileText text={problem} /></p>}
    </section>
  );
}

/** The bar's opt-in and the preference Nimble needs from macOS. */
export default function BarSettingsSection() {
  const [status, setStatus] = useState<BarSettingsStatus | null>(null);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const latest = useRef({ request: 0 });

  const load = useCallback(async (options?: BarSettingsRequest) => {
    const request = ++latest.current.request;
    try {
      const next = await barSettings(options);
      if (request === latest.current.request) {
        setStatus(next);
        setMessage(null);
      }
    } catch (error) {
      if (request === latest.current.request || options) setMessage(String(error));
    }
  }, []);

  useEffect(() => {
    const pending = latest.current;
    const reload = () => void load();
    reload();
    window.addEventListener("focus", reload);
    const stop = listen<{ file?: string }>(CONFIG_CHANGED_EVENT, ({ payload }) => {
      if (!payload?.file || payload.file === "settings") reload();
    });
    return () => {
      pending.request += 1;
      window.removeEventListener("focus", reload);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [load]);

  const save = (options: BarSettingsRequest) => {
    setSaving(true);
    void load(options).finally(() => setSaving(false));
  };
  const setEnabled = (enabled: boolean) => save({ enabled });

  return (
    <>
      <div>
        <h3>Workspace bar</h3>
        <p className="sub">Switch Workspaces from the top of each display.</p>
      </div>
      <section className="set-group">
        <div className="set-row">
          <div>
            <b>Show Workspace bar</b>
            <p>Leave room for the bar above tiled windows.</p>
          </div>
          <Switch label="Show Workspace bar" checked={status?.enabled ?? false} disabled={!status || saving} onChange={setEnabled} />
        </div>
        {status && !status.menuBarAutoHide && (
          <div className="set-row">
            <div>
              <b>Hide the macOS menu bar</b>
              <p>In System Settings, set <strong>Automatically hide and show the menu bar</strong> to <strong>Always</strong>.</p>
            </div>
            <button type="button" className="btn sm" onClick={() => void load({ openMenuBarSettings: true })}>Open System Settings</button>
          </div>
        )}
      </section>
      {status?.enabled && status.displays.map((display) => (
        <DisplayChoices key={display.id} display={display} disabled={saving} onChange={(change) => save({ display: change })} />
      ))}
      {status?.enabled && <RefreshCommandRow />}
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}
