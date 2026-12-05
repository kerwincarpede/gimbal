import { useState } from "react";
import Dialog from "../../app/Dialog";
import { Switch } from "../../app/controls";
import { useToast } from "../../app/toast";
import { barSettings } from "../../bar/api";
import BarSettingsSection from "../../bar/BarSettingsSection";
import FocusPage, { FOCUS_TAB_KEY } from "../../focus/FocusPage";
import { remember } from "../../leader/storage";
import "../../app/settings.css";
import "../../bar/bar-page.css";

/** The bar's switch inline, and its look and readings in dialogs. */
export function BarControls({ barOn, onChanged, place, look = true, readings = true }: {
  barOn: boolean;
  onChanged: () => void;
  place: string;
  look?: boolean;
  readings?: boolean;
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
        <Switch label="Workspace bar" checked={barOn} disabled={busy} onChange={turn} />
        <p className="ws-muted">{barOn ? `Showing on ${place}.` : "Off. Its place stays on the map as a dashed strip."}</p>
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
