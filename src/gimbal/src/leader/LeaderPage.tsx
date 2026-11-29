import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import Settings from "../app/Settings";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import type { ConfigSnapshot } from "../runtime/types";
import { leader } from "./api";
import MenuEditor from "./MenuEditor";
import { menuProblem } from "./navigation";
import Setup from "./Setup";
import { leaderConfigOf } from "./config";
import type { LeaderConfig, LeaderStatus } from "./types";
import "./leader.css";

/** The main window's leader setup, menu editor and settings. */
export default function LeaderPage() {
  const [snapshot, setSnapshot] = useState<ConfigSnapshot | null>(null);
  const [config, setConfig] = useState<LeaderConfig | null>(null);
  const [status, setStatus] = useState<LeaderStatus | null>(null);
  const [dirty, setDirty] = useState(false);
  const [changedOutside, setChangedOutside] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const adopt = useCallback((next: ConfigSnapshot) => {
    setSnapshot(next);
    setConfig(leaderConfigOf(next));
    setDirty(false);
    setChangedOutside(false);
    setMessage(next.recoveredFrom ? `The configuration could not be read, so the last good copy was opened. ${next.recoveredFrom}` : null);
  }, []);

  const reload = useCallback(() => {
    runtime({ kind: "load" }).then(adopt).catch((e: unknown) => setMessage(String(e)));
  }, [adopt]);

  useEffect(() => {
    reload();
    leader({ kind: "status" }).then(setStatus).catch(() => setStatus(null));
  }, [reload]);

  // The backend's folder watch announces outside edits as they happen.
  useEffect(() => {
    const stop = listen<{ revision: string }>(CONFIG_CHANGED_EVENT, (event) => {
      if (snapshot && event.payload.revision !== snapshot.revision) setChangedOutside(true);
    });
    return () => {
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [snapshot]);

  // A backstop for folders the watch cannot see: check when the window comes back.
  useEffect(() => {
    const check = () => {
      if (!snapshot) return;
      runtime({ kind: "revision" })
        .then((revision) => {
          if (revision !== snapshot.revision) setChangedOutside(true);
        })
        .catch(() => {});
    };
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, [snapshot]);

  if (!snapshot || !config) return <p className="loading">{message ?? "Loading…"}</p>;

  const save = (next: LeaderConfig, keepDirty = false) => {
    runtime({ kind: "saveNamespace", namespace: "leader", value: next, basedOn: snapshot.revision })
      .then(({ revision }) => {
        setSnapshot({ ...snapshot, revision, document: { ...snapshot.document, namespaces: { ...snapshot.document.namespaces, leader: next } } });
        setDirty(keepDirty);
        setMessage("Saved.");
      })
      .catch((e: unknown) => {
        setMessage(String(e));
        if (String(e).includes("changed outside Gimbal")) setChangedOutside(true);
      });
  };

  const edit = (next: LeaderConfig) => {
    setConfig(next);
    setDirty(true);
  };

  return (
    <div className="leader-page">
      {status && (
        <Setup
          status={status}
          shortcut={config.rootShortcut}
          onChosen={(rootShortcut) => {
            // Only the shortcut is saved; unsaved menu edits stay unsaved.
            setConfig({ ...config, rootShortcut });
            save({ ...leaderConfigOf(snapshot), rootShortcut }, dirty);
          }}
        />
      )}
      <MenuEditor config={config} onChange={edit} />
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
        <button type="button" className="cta" disabled={!dirty || menuProblem(config.items) !== null} onClick={() => save(config)}>
          Save
        </button>
      </div>
      {changedOutside && (
        <p role="alert">
          The configuration changed outside Gimbal.{" "}
          <button type="button" onClick={reload}>
            Reload
          </button>
        </p>
      )}
      {message && <p role="status">{message}</p>}
      <Settings snapshot={snapshot} onReplaced={adopt} />
    </div>
  );
}
