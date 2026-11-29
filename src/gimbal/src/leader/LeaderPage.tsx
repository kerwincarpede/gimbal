import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import Settings from "../app/Settings";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import type { ConfigSnapshot, Platform } from "../runtime/types";
import { leader, TRIGGER_STATUS_EVENT } from "./api";
import MenuEditor from "./MenuEditor";
import { menuProblem } from "./navigation";
import Setup from "./Setup";
import { leaderConfigOf } from "./config";
import type { LeaderConfig, LeaderStatus } from "./types";
import { workspace, type Profile } from "../workspace/api";
import { triggerProblem } from "./triggers";
import "./leader.css";

/** The main window's leader setup, menu editor and settings. */
export default function LeaderPage() {
  const [snapshot, setSnapshot] = useState<ConfigSnapshot | null>(null);
  const [config, setConfig] = useState<LeaderConfig | null>(null);
  const [status, setStatus] = useState<LeaderStatus | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [editorVersion, setEditorVersion] = useState(0);
  const [changedOutside, setChangedOutside] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [hostPlatform, setHostPlatform] = useState<Platform | null>(null);
  const revisionRef = useRef<string | null>(null);

  // Workspace actions store only a profile ID; the names and the check for
  // removed profiles come from the workspace feature's own reading.
  const reloadProfiles = useCallback(() => {
    workspace({ kind: "load" })
      .then((next) => setProfiles(next.config.profiles))
      .catch(() => setProfiles(null));
  }, []);

  useEffect(() => {
    runtime({ kind: "platform" })
      .then((next) => setHostPlatform(next ?? null))
      .catch(() => {});
  }, []);

  useEffect(() => {
    reloadProfiles();
    const stop = listen(CONFIG_CHANGED_EVENT, reloadProfiles);
    window.addEventListener("focus", reloadProfiles);
    return () => {
      window.removeEventListener("focus", reloadProfiles);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reloadProfiles]);

  const adopt = useCallback((next: ConfigSnapshot, defaultTrigger: LeaderStatus["defaultTrigger"]) => {
    revisionRef.current = next.revision;
    setSnapshot(next);
    setConfig(leaderConfigOf(next, defaultTrigger));
    setEditorVersion((version) => version + 1);
    setDirty(false);
    setChangedOutside(false);
    setMessage(next.recoveredFrom ? `The configuration could not be read, so the last good copy was opened. ${next.recoveredFrom}` : null);
  }, []);

  const refreshStatus = useCallback(() => {
    leader({ kind: "status" }).then(setStatus).catch(() => {});
  }, []);

  const reload = useCallback(() => {
    Promise.all([runtime({ kind: "load" }), leader({ kind: "status" })])
      .then(([loaded, current]) => {
        setStatus(current);
        adopt(loaded, current.defaultTrigger);
      })
      .catch((e: unknown) => setMessage(String(e)));
  }, [adopt]);

  useEffect(() => {
    reload();
    const stop = listen(TRIGGER_STATUS_EVENT, refreshStatus);
    window.addEventListener("focus", refreshStatus);
    return () => {
      window.removeEventListener("focus", refreshStatus);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload, refreshStatus]);

  // The backend's folder watch announces outside edits as they happen.
  useEffect(() => {
    const stop = listen<{ revision: string }>(CONFIG_CHANGED_EVENT, (event) => {
      if (revisionRef.current && event.payload.revision !== revisionRef.current) setChangedOutside(true);
    });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  // A backstop for folders the watch cannot see: check when the window comes back.
  useEffect(() => {
    const check = () => {
      if (!revisionRef.current) return;
      runtime({ kind: "revision" })
        .then((revision) => {
          if (revisionRef.current && revision !== revisionRef.current) setChangedOutside(true);
        })
        .catch(() => {});
    };
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);

  if (!snapshot || !config) return <p className="loading">{message ?? "Loading…"}</p>;

  const save = (next: LeaderConfig) => {
    setSaving(true);
    leader({ kind: "saveConfig", config: next, basedOn: snapshot.revision })
      .then(({ revision }) => {
        revisionRef.current = revision;
        setSnapshot({ ...snapshot, revision, document: { ...snapshot.document, namespaces: { ...snapshot.document.namespaces, leader: next } } });
        setDirty(false);
        setChangedOutside(false);
        setMessage("Saved.");
      })
      .catch((e: unknown) => {
        setMessage(String(e));
        if (String(e).includes("changed outside Gimbal")) setChangedOutside(true);
      })
      .finally(() => setSaving(false));
  };

  const edit = (next: LeaderConfig) => {
    setConfig(next);
    setDirty(true);
  };

  return (
    <div className="leader-page">
      <fieldset className="leader-editing" disabled={saving}>
      {status && <Setup key={`setup-${editorVersion}`} status={status} config={config} onChange={edit} />}
      <MenuEditor key={`menu-${editorVersion}`} config={config} profiles={profiles} hostPlatform={hostPlatform} onChange={edit} />
      <label>
        Show options
        <select value={config.helpMode} onChange={(e) => edit({ ...config, helpMode: e.target.value as LeaderConfig["helpMode"] })}>
          <option value="delayed">After a pause</option>
          <option value="always">Always</option>
          <option value="never">Never</option>
        </select>
      </label>
      {config.helpMode === "delayed" && (
        <label>
          Pause (ms)
          <input type="number" min={0} value={config.helpDelayMs} onChange={(e) => edit({ ...config, helpDelayMs: Number(e.target.value) })} />
        </label>
      )}
      <div className="menu-row">
        <button type="button" className="cta" disabled={!dirty || changedOutside || menuProblem(config.items, profiles ?? undefined) !== null || triggerProblem(config.triggers, config.items) !== null} onClick={() => save(config)}>
          Save
        </button>
      </div>
      </fieldset>
      {changedOutside && (
        <p role="alert">
          The configuration changed outside Gimbal.{" "}
          <button type="button" onClick={reload}>
            Reload
          </button>
        </p>
      )}
      {message && <p role="status">{message}</p>}
      <fieldset className="leader-settings" disabled={saving}>
        {dirty && <p className="hint">Save your edits before importing a configuration or changing its folder.</p>}
        <Settings snapshot={snapshot} onReplaced={(replacement) => {
          if (dirty) {
            setChangedOutside(true);
            return;
          }
          adopt(replacement, status?.defaultTrigger ?? null);
        }} />
      </fieldset>
    </div>
  );
}
