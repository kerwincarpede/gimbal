import { useCallback, useEffect, useState } from "react";
import Settings from "../app/Settings";
import { runtime } from "../runtime/api";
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

  // Notices edits made outside Gimbal when the window comes back.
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

  const save = (next: LeaderConfig) => {
    runtime({ kind: "saveNamespace", namespace: "leader", value: next, basedOn: snapshot.revision })
      .then(({ revision }) => {
        setSnapshot({ ...snapshot, revision, document: { ...snapshot.document, namespaces: { ...snapshot.document.namespaces, leader: next } } });
        setDirty(false);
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
            const next = { ...config, rootShortcut };
            setConfig(next);
            save(next);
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
