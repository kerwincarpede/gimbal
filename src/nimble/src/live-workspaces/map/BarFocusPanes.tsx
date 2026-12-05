import { useEffect, useState, type CSSProperties } from "react";
import Dialog from "../../app/Dialog";
import { Segmented, Switch } from "../../app/controls";
import { useToast } from "../../app/toast";
import { barSettings, type BarDisplayStatus } from "../../bar/api";
import BarSettingsSection, { DisplayChoices } from "../../bar/BarSettingsSection";
import { copyName, storedPreset, type PresetMarker, type PresetTheme, type PresetValues, type PresetWorkspacesPlace } from "../../bar/preset";
import { BAR_LAYOUTS, arrangeWidgets, moveWidget, setWidgetEnabled } from "../../bar/widgets";
import FocusPage, { FOCUS_TAB_KEY } from "../../focus/FocusPage";
import { PRESETS, applyLook, applyPreset, currentChoice, hexOf, tune, type Look } from "../../focus/highlight";
import { useHighlight } from "../../focus/useHighlight";
import { remember } from "../../leader/storage";
import { BAR_PART_NAMES } from "../selection";
import { widgetId, type Reading } from "./readings";
import { useBarSettings, type BarLook } from "./useBarSettings";
import "../../app/settings.css";
import "../../bar/bar-page.css";

function Toggle({ label, visible = label, checked, disabled, onChange }: {
  label: string;
  visible?: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (next: boolean) => void;
}) {
  return <div className="ws-toggle"><Switch label={label} checked={checked} disabled={disabled} onChange={onChange} /> <span aria-hidden="true">{visible}</span></div>;
}

function LookNote({ look, busy, onDuplicate }: { look: BarLook; busy: boolean; onDuplicate: () => void }) {
  if (!look.readOnly) return null;
  return (
    <p className="ws-muted">
      {look.name} is read-only.{" "}
      <button type="button" className="ws-link" disabled={busy} onClick={onDuplicate}>Duplicate it</button> to change it.
    </p>
  );
}

function useLookEditing(onChanged: () => void) {
  const bar = useBarSettings(onChanged);
  const { status, look, save, busy } = bar;
  const change = (next: Partial<PresetValues>) => {
    if (!look || look.readOnly) return;
    void save({ preset: { save: { name: look.name, values: storedPreset({ ...look.values, ...next }) } } });
  };
  const duplicate = () => {
    if (!look) return;
    const name = copyName(look.name, (status?.presets ?? []).map((preset) => preset.name));
    void save({ preset: { save: { name, values: storedPreset(look.values) }, select: name } });
  };
  return { ...bar, change, duplicate, busy };
}

export function BarControls({ barOn, onChanged, place, displayId = null, toggle = true }: {
  barOn: boolean;
  onChanged: () => void;
  place: string;
  displayId?: string | null;
  toggle?: boolean;
}) {
  const { status, look, busy, save, change, duplicate } = useLookEditing(onChanged);
  const [dialog, setDialog] = useState<"all" | "readings" | null>(null);
  const display = displayId ? status?.displays.find((entry) => entry.id === displayId) : undefined;
  return (
    <>
      <section className="ws-card">
        {toggle && <>
          <Toggle label="Workspace bar" checked={barOn} disabled={busy || !status} onChange={(enabled) => void save({ enabled })} />
          <p className="ws-muted">{barOn ? `Showing on ${place}.` : "Off. Its place stays on the map as a dashed strip."}</p>
        </>}
      </section>
      {barOn && look && <section className="ws-card" aria-labelledby="ws-bar-look">
        <h3 id="ws-bar-look">Look</h3>
        <label className="ws-field"><span>Look</span>
          <select value={look.name} disabled={busy} onChange={(event) => void save({ preset: { select: event.currentTarget.value } })}>
            {(status?.presets?.length ? status.presets : [{ name: look.name }]).map((preset) => <option key={preset.name}>{preset.name}</option>)}
          </select>
        </label>
        <div className="ws-field"><span>Theme</span>
          <Segmented<PresetTheme> label="Theme" size="sm" value={look.values.theme}
            options={[{ value: "glass", label: "Glass", disabled: look.readOnly ? "Read-only look" : undefined }, { value: "black", label: "Black", disabled: look.readOnly ? "Read-only look" : undefined }]}
            onChange={(theme) => change({ theme })} />
        </div>
        <LookNote look={look} busy={busy} onDuplicate={duplicate} />
        <div className="ws-buttons">
          {!look.readOnly && <button type="button" className="btn" disabled={busy} onClick={duplicate}>Duplicate</button>}
          <button type="button" className="btn" onClick={() => setDialog("all")}>Edit look…</button>
        </div>
      </section>}
      {barOn && display && <section className="ws-card" aria-labelledby="ws-bar-here">
        <h3 id="ws-bar-here">On {display.name}</h3>
        <BarLayoutField display={display} busy={busy} onChange={(layout) => void save({ display: { id: display.id, layout } })} />
        <button type="button" className="btn" onClick={() => setDialog("readings")}>Readings on {display.name}…</button>
      </section>}
      {dialog === "all" && <Dialog title="Edit look" eyebrow="Workspace bar" className="ws-wide-dialog"
        onClose={() => { setDialog(null); onChanged(); }}>
        <div className="dlg-body set bar-page"><BarSettingsSection /></div>
      </Dialog>}
      {dialog === "readings" && display && <ReadingsDialog displayId={display.id} onClose={() => { setDialog(null); onChanged(); }} />}
    </>
  );
}

function BarLayoutField({ display, busy, onChange }: { display: BarDisplayStatus; busy: boolean; onChange: (layout: BarDisplayStatus["layout"]) => void }) {
  return (
    <label className="ws-field"><span>Bar layout</span>
      <select value={display.layout} disabled={busy} onChange={(event) => onChange(event.currentTarget.value as BarDisplayStatus["layout"])}>
        {BAR_LAYOUTS.map((layout) => <option key={layout.value} value={layout.value}>{layout.label}</option>)}
      </select>
    </label>
  );
}

export function DisplayBarControls({ displayId, onChanged }: { displayId: string; onChanged: () => void }) {
  const { status, busy, save } = useBarSettings(onChanged);
  const [open, setOpen] = useState(false);
  const display = status?.displays.find((entry) => entry.id === displayId);
  if (!display) return null;
  return (
    <section className="ws-card" aria-labelledby="ws-display-bar">
      <h3 id="ws-display-bar">Workspace bar</h3>
      <BarLayoutField display={display} busy={busy} onChange={(layout) => void save({ display: { id: display.id, layout } })} />
      <button type="button" className="btn" onClick={() => setOpen(true)}>Readings on {display.name}…</button>
      {open && <ReadingsDialog displayId={display.id} onClose={() => { setOpen(false); onChanged(); }} />}
    </section>
  );
}

function ReadingsDialog({ displayId, onClose }: { displayId: string; onClose: () => void }) {
  const { status, busy, save } = useBarSettings();
  const display = status?.displays.find((entry) => entry.id === displayId);
  return (
    <Dialog title={`Readings on ${display?.name ?? "this display"}`} eyebrow="Workspace bar" className="ws-wide-dialog" onClose={onClose}>
      <div className="dlg-body set bar-page">
        {display ? <DisplayChoices display={display} disabled={busy} onChange={(change) => void save({ display: change })} /> : <p className="ws-muted">Loading…</p>}
      </div>
    </Dialog>
  );
}

const MARKERS: { value: PresetMarker; label: string }[] = [
  { value: "pill", label: "Pill" }, { value: "ring", label: "Ring" }, { value: "bar", label: "Bar" }, { value: "dot", label: "Dot" },
];
const PLACES: { value: PresetWorkspacesPlace; label: string }[] = [
  { value: "notch", label: "At the notch" }, { value: "auto", label: "Left if no notch" }, { value: "left", label: "Left" },
];

export function NumbersControls({ onChanged }: { onChanged: () => void }) {
  const { look, busy, change, duplicate } = useLookEditing(onChanged);
  if (!look) return null;
  const locked = look.readOnly ? "Read-only look" : undefined;
  return (
    <section className="ws-card" aria-labelledby="ws-numbers-look">
      <h3 id="ws-numbers-look">In the {look.name} look</h3>
      <div className="ws-field"><span>Current Workspace</span>
        <Segmented<PresetMarker> label="Current Workspace" size="sm" value={look.values.cur}
          options={MARKERS.map((marker) => ({ ...marker, disabled: locked }))} onChange={(cur) => change({ cur })} />
      </div>
      <div className="ws-field"><span>Where the numbers sit</span>
        <Segmented<PresetWorkspacesPlace> label="Where the numbers sit" size="sm" value={look.values.wsPlace}
          options={PLACES.map((place) => ({ ...place, disabled: locked }))} onChange={(wsPlace) => change({ wsPlace })} />
      </div>
      <LookNote look={look} busy={busy} onDuplicate={duplicate} />
    </section>
  );
}

export function ReadingControls({ part, displayId, place, onChanged }: {
  part: Reading;
  displayId: string;
  place: string;
  onChanged: () => void;
}) {
  const toast = useToast();
  const [display, setDisplay] = useState<BarDisplayStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    let gone = false;
    barSettings().then((status) => { if (!gone) setDisplay(status.displays.find((entry) => entry.id === displayId) ?? null); }).catch(() => {});
    return () => { gone = true; };
  }, [displayId]);
  if (!display) return null;
  const id = widgetId(part);
  const choices = arrangeWidgets(display.widgets);
  const choice = choices.find((entry) => entry.id === id);
  if (!choice) return null;
  const save = (widgets: BarDisplayStatus["widgets"]) => {
    setBusy(true);
    barSettings({ display: { id: displayId, widgets } })
      .then((status) => { setDisplay(status.displays.find((entry) => entry.id === displayId) ?? null); onChanged(); })
      .catch((error: unknown) => toast(String(error), "warn"))
      .finally(() => setBusy(false));
  };
  const index = choices.indexOf(choice);
  return (
    <section className="ws-card">
      <Toggle label={`Show ${BAR_PART_NAMES[part]} on ${place}`} visible={`Show on ${place}`} checked={choice.enabled} disabled={busy}
        onChange={(enabled) => save(setWidgetEnabled(choices, id, enabled))} />
      <div className="ws-buttons">
        <button type="button" className="btn" disabled={busy || !choice.enabled || index === 0} onClick={() => save(moveWidget(choices, id, -1))}>Move left</button>
        <button type="button" className="btn" disabled={busy || !choice.enabled || index === choices.length - 1} onClick={() => save(moveWidget(choices, id, 1))}>Move right</button>
      </div>
      {!choice.enabled && <p className="ws-muted">Hidden. Show it to move it.</p>}
      <button type="button" className="btn" onClick={() => setOpen(true)}>Every reading on {place}…</button>
      {open && <ReadingsDialog displayId={displayId} onClose={() => {
        setOpen(false);
        onChanged();
        barSettings().then((status) => setDisplay(status.displays.find((entry) => entry.id === displayId) ?? null)).catch(() => {});
      }} />}
    </section>
  );
}

type ColourChoice = "accent" | "system" | "desk" | "custom";

function colourChoice(color: string): ColourChoice {
  return color === "accent" || color === "system" || color === "desk" ? color : "custom";
}

export function FocusControls() {
  const [settings, save] = useHighlight();
  const [open, setOpen] = useState<string | null>(null);
  const choice = currentChoice(settings);
  const style = choice.kind === "preset" ? choice.id : choice.kind === "saved" ? `saved:${choice.name}` : "custom";
  const colour = colourChoice(settings.color);
  const shape = (change: Partial<Look>) => void save(tune(settings, change));
  const show = (tab: string) => {
    remember(FOCUS_TAB_KEY, tab);
    setOpen(tab);
  };
  return (
    <>
      <section className="ws-card">
        <Toggle label="Focus highlight" checked={settings.enabled} onChange={(enabled) => void save({ ...settings, enabled })} />
        <p className="ws-muted">{settings.enabled ? "Marks the window that has the keyboard." : "Off. Turn it on to mark the window that has the keyboard."}</p>
      </section>
      <section className="ws-card" aria-labelledby="ws-focus-look">
        <h3 id="ws-focus-look">Look</h3>
        <label className="ws-field"><span>Style</span>
          <select value={style} onChange={(event) => {
            const value = event.currentTarget.value;
            if (value.startsWith("saved:")) {
              const saved = settings.presets.find((preset) => preset.name === value.slice(6));
              if (saved) void save(applyLook(settings, saved));
            } else if (value !== "custom") void save(applyPreset(settings, value as (typeof PRESETS)[number]["id"]));
          }}>
            {PRESETS.map((preset) => <option key={preset.id} value={preset.id}>{preset.name}</option>)}
            {settings.presets.map((preset) => <option key={preset.name} value={`saved:${preset.name}`}>{preset.name}</option>)}
            {style === "custom" && <option value="custom">Custom</option>}
          </select>
        </label>
        <div className="ws-field"><span>Colour</span>
          <span className="ws-inline">
            <Segmented<ColourChoice> label="Colour" size="sm" value={colour}
              onChange={(next) => shape({ color: next === "custom" ? hexOf(settings.color) : next })}
              options={[{ value: "accent", label: "Accent" }, { value: "system", label: "System" }, { value: "desk", label: "Workspace" }, { value: "custom", label: "Custom" }]} />
            {colour === "custom" && <input type="color" aria-label="Custom colour" value={hexOf(settings.color)} onChange={(event) => shape({ color: event.target.value.toLowerCase() })} />}
          </span>
        </div>
        <div className="ws-field"><span>Width</span>
          <span className="focus-range">
            <input type="range" aria-label="Width" min={1} max={12} value={settings.width} style={{ "--p": `${((settings.width - 1) / 11) * 100}%` } as CSSProperties}
              onChange={(event) => shape({ width: Number(event.currentTarget.value) })} />
            <output className="mono">{settings.width} px</output>
          </span>
        </div>
        <div className="ws-buttons">
          <button type="button" className="btn" onClick={() => show("customise")}>More options…</button>
          <button type="button" className="btn" onClick={() => show("when")}>When it shows…</button>
        </div>
      </section>
      {open && <Dialog title="Focus highlight" className="ws-wide-dialog" onClose={() => setOpen(null)}>
        <div className="dlg-body"><FocusPage key={open} /></div>
      </Dialog>}
    </>
  );
}
