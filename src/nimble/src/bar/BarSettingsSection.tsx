import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import FileText from "../app/FileText";
import { Switch } from "../app/controls";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { barSettings, type BarSettingsRequest, type BarSettingsStatus } from "./api";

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

  const setEnabled = (enabled: boolean) => {
    setSaving(true);
    void load({ enabled }).finally(() => setSaving(false));
  };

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
      {message && <p className="msg bad" role="alert"><FileText text={message} /></p>}
    </>
  );
}
