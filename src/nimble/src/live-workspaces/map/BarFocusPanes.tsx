import { useEffect, useState } from "react";
import Dialog from "../../app/Dialog";
import { Switch } from "../../app/controls";
import { useToast } from "../../app/toast";
import { barSettings, type BarDisplayStatus } from "../../bar/api";
import { arrangeWidgets, moveWidget, setWidgetEnabled } from "../../bar/widgets";
import { BAR_PART_NAMES } from "../selection";
import { widgetId, type Reading } from "./readings";
import BarSettingsSection from "../../bar/BarSettingsSection";
import FocusPage, { FOCUS_TAB_KEY } from "../../focus/FocusPage";
import { remember } from "../../leader/storage";
import "../../app/settings.css";
import "../../bar/bar-page.css";

/** The bar's switch inline, and its look and readings in dialogs. */
export function BarControls({ barOn, onChanged, place, look = true, readings = true, toggle = true }: {
  barOn: boolean;
  onChanged: () => void;
  place: string;
  look?: boolean;
  readings?: boolean;
  /** Shows the switch for the bar on every display. */
  toggle?: boolean;
}) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const [dialog, setDialog] = useState<"look" | "readings" | null>(null);
  const turn = (enabled: boolean) => {
    setBusy(true);
    barSettings({ enabled }).then(onChanged).catch((error: unknown) => toast(String(error), "warn")).finally(() => setBusy(false));
  };
  return (
    <>
      <section className="ws-card">
        {toggle && <>
          <div className="ws-toggle"><Switch label="Workspace bar" checked={barOn} disabled={busy} onChange={turn} /> <span aria-hidden="true">Workspace bar</span></div>
          <p className="ws-muted">{barOn ? `Showing on ${place}.` : "Off. Its place stays on the map as a dashed strip."}</p>
        </>}
        <div className="ws-buttons">
          {look && <button type="button" className="btn" onClick={() => setDialog("look")}>Edit look…</button>}
          {readings && <button type="button" className="btn" onClick={() => setDialog("readings")}>Readings…</button>}
        </div>
      </section>
      {dialog && <Dialog title={dialog === "look" ? "Edit look" : "Readings"} eyebrow="Workspace bar" className="ws-wide-dialog"
        onClose={() => { setDialog(null); onChanged(); }}>
        <div className="dlg-body set bar-page"><BarSettingsSection /></div>
      </Dialog>}
    </>
  );
}

/** A reading on one display's bar: show or hide it there, and move it left or right. */
export function ReadingControls({ part, displayId, place, onChanged }: {
  part: Reading;
  displayId: string;
  place: string;
  onChanged: () => void;
}) {
  const toast = useToast();
  const [display, setDisplay] = useState<BarDisplayStatus | null>(null);
  const [busy, setBusy] = useState(false);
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
      <div className="ws-toggle"><Switch label={`Show ${BAR_PART_NAMES[part]} on ${place}`} checked={choice.enabled} disabled={busy}
        onChange={(enabled) => save(setWidgetEnabled(choices, id, enabled))} /> <span aria-hidden="true">Show on {place}</span></div>
      <div className="ws-buttons">
        <button type="button" className="btn" disabled={busy || !choice.enabled || index === 0} onClick={() => save(moveWidget(choices, id, -1))}>Move left</button>
        <button type="button" className="btn" disabled={busy || !choice.enabled || index === choices.length - 1} onClick={() => save(moveWidget(choices, id, 1))}>Move right</button>
      </div>
      {!choice.enabled && <p className="ws-muted">Hidden. Show it to move it.</p>}
    </section>
  );
}

/** Opens the focus highlight's settings in a dialog, at the tab the button names. */
export function FocusControls() {
  const [open, setOpen] = useState<string | null>(null);
  const show = (tab: string) => {
    remember(FOCUS_TAB_KEY, tab);
    setOpen(tab);
  };
  return (
    <>
      <section className="ws-card">
        <p>Style and colour, width, corners and motion.</p>
        <div className="ws-buttons">
          <button type="button" className="btn" onClick={() => show("presets")}>Style…</button>
          <button type="button" className="btn" onClick={() => show("customise")}>Customise…</button>
          <button type="button" className="btn" onClick={() => show("when")}>When it shows…</button>
        </div>
      </section>
      {open && <Dialog title="Focus highlight" className="ws-wide-dialog" onClose={() => setOpen(null)}>
        <div className="dlg-body"><FocusPage key={open} /></div>
      </Dialog>}
    </>
  );
}
