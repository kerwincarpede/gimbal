import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import FileText from "../app/FileText";
import { Segmented, Switch, type SegmentOption } from "../app/controls";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { barSettings, type BarDisplayStatus, type BarSettingsRequest, type BarSettingsStatus } from "./api";
import { arrangeWidgets, moveWidget, setWidgetEnabled } from "./widgets";

type DisplayChange = NonNullable<BarSettingsRequest["display"]>;

const LAYOUTS: SegmentOption<BarDisplayStatus["layout"]>[] = [
  { value: "auto", label: "Default" },
  { value: "wings", label: "Three wings" },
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
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}
