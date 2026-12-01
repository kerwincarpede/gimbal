import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import { leader, TRIGGER_STATUS_EVENT } from "./api";
import type { LeaderConfig, LeaderStatus } from "./types";

/** JSON with sorted keys, so two copies of one configuration compare equal. */
function stable(value: unknown): string {
  return JSON.stringify(value, (_, inner: unknown) =>
    inner && typeof inner === "object" && !Array.isArray(inner)
      ? Object.fromEntries(Object.entries(inner as Record<string, unknown>).sort(([a], [b]) => a.localeCompare(b)))
      : inner,
  );
}

export interface Leaders {
  /** The configuration as edited, or null until it loads. */
  config: LeaderConfig | null;
  /** The configuration as saved. */
  saved: LeaderConfig | null;
  status: LeaderStatus | null;
  dirty: boolean;
  saving: boolean;
  /** The file changed outside Nimble while there were edits. */
  changedOutside: boolean;
  error: string | null;
  recoveredFrom: string | null;
  edit: (next: LeaderConfig) => void;
  /** Saves the edits, or `next` when given; resolves to whether they were saved. */
  save: (next?: LeaderConfig) => Promise<boolean>;
  discard: () => void;
  reload: () => void;
}

/**
 * The leaders and their menus. Edits stay a draft until saved, by autosave
 * or the save bar; an edit made outside Nimble blocks saving until Reload.
 */
export function useLeaderStore(): Leaders {
  const [saved, setSaved] = useState<LeaderConfig | null>(null);
  const [config, setConfig] = useState<LeaderConfig | null>(null);
  const [status, setStatus] = useState<LeaderStatus | null>(null);
  const [saving, setSaving] = useState(false);
  const [changedOutside, setChangedOutside] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recoveredFrom, setRecoveredFrom] = useState<string | null>(null);
  const revision = useRef<string | null>(null);
  const dirtyRef = useRef(false);
  const dirty = !!config && config !== saved;

  const savedRef = useRef<LeaderConfig | null>(null);
  useEffect(() => {
    dirtyRef.current = dirty;
    savedRef.current = saved;
  }, [dirty, saved]);

  const reload = useCallback(() => {
    leader({ kind: "load" })
      .then((loaded) => {
        revision.current = loaded.revision;
        setSaved(loaded.config);
        setConfig(loaded.config);
        setRecoveredFrom(loaded.recoveredFrom);
        setChangedOutside(false);
        setError(null);
      })
      .catch((reason: unknown) => setError(String(reason)));
  }, []);

  /**
   * The file changed while there are edits. A save of another part of the
   * configuration (such as a workspace) leaves the leaders as saved, so the
   * edits carry on against the new revision; anything else blocks saving.
   */
  const follow = useCallback(() => {
    leader({ kind: "load" })
      .then((loaded) => {
        // Our own save's announcement can arrive before its reply: nothing to do.
        if (loaded.revision === revision.current) return;
        // A file broken outside Nimble, or fixed again, says so at once.
        setRecoveredFrom(loaded.recoveredFrom);
        if (stable(loaded.config) === stable(savedRef.current)) {
          revision.current = loaded.revision;
          // A save refused while the file was broken can try again.
          setError(null);
        } else setChangedOutside(true);
      })
      .catch(() => setChangedOutside(true));
  }, []);

  const refreshStatus = useCallback(() => {
    leader({ kind: "status" }).then(setStatus).catch(() => {});
  }, []);

  useEffect(() => {
    reload();
    refreshStatus();
    const stops = [
      listen(TRIGGER_STATUS_EVENT, refreshStatus),
      // The folder watch announces outside edits; without edits of our own, follow them.
      listen<{ revision: string }>(CONFIG_CHANGED_EVENT, (event) => {
        if (!revision.current || event.payload?.revision === revision.current) return;
        if (dirtyRef.current) follow();
        else reload();
      }),
    ];
    // A backstop for folders the watch cannot see.
    const focus = () => {
      refreshStatus();
      if (!revision.current) return;
      runtime({ kind: "revision" })
        .then((now) => {
          if (!revision.current || now === revision.current) return;
          if (dirtyRef.current) follow();
          else reload();
        })
        .catch(() => {});
    };
    window.addEventListener("focus", focus);
    return () => {
      window.removeEventListener("focus", focus);
      for (const stop of stops) void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload, refreshStatus, follow]);

  const save = useCallback(async (next?: LeaderConfig) => {
    const target = next ?? config;
    if (!target || !revision.current) return false;
    setSaving(true);
    try {
      const result = await leader({ kind: "saveConfig", config: target, basedOn: revision.current });
      revision.current = result.revision;
      setSaved(target);
      // Keep edits made while the save ran, as autosave does while you type.
      setConfig((current) => (current === config ? target : current));
      setError(null);
      setChangedOutside(false);
      return true;
    } catch (reason) {
      const message = String(reason);
      setError(message);
      if (message.includes("changed outside Nimble")) setChangedOutside(true);
      return false;
    } finally {
      setSaving(false);
    }
  }, [config]);

  const edit = useCallback((next: LeaderConfig) => {
    setConfig(next);
    setError(null);
  }, []);

  const discard = useCallback(() => {
    setConfig(saved);
    setError(null);
  }, [saved]);

  return { config, saved, status, dirty, saving, changedOutside, error, recoveredFrom, edit, save, discard, reload };
}

export const LeadersContext = createContext<Leaders>({
  config: null,
  saved: null,
  status: null,
  dirty: false,
  saving: false,
  changedOutside: false,
  error: null,
  recoveredFrom: null,
  edit: () => {},
  save: async () => false,
  discard: () => {},
  reload: () => {},
});

/** The window's leaders, shared by Leader Cuts, the workspace inspector and the toolbar. */
export function useLeaders(): Leaders {
  return useContext(LeadersContext);
}
