import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { CONFIG_CHANGED_EVENT, runtime } from "../runtime/api";
import { leader, TRIGGER_STATUS_EVENT } from "./api";
import type { LeaderConfig, LeaderStatus } from "./types";

function stable(value: unknown): string {
  return JSON.stringify(value, (_, inner: unknown) =>
    inner && typeof inner === "object" && !Array.isArray(inner)
      ? Object.fromEntries(Object.entries(inner as Record<string, unknown>).sort(([a], [b]) => a.localeCompare(b)))
      : inner,
  );
}

export interface Leaders {
  config: LeaderConfig | null;
  saved: LeaderConfig | null;
  status: LeaderStatus | null;
  dirty: boolean;
  saving: boolean;
  changedOutside: boolean;
  error: string | null;
  recoveredFrom: string | null;
  edit: (next: LeaderConfig) => void;
  save: (next?: LeaderConfig) => Promise<boolean>;
  discard: () => void;
  reload: () => void;
}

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

  const follow = useCallback(() => {
    leader({ kind: "load" })
      .then((loaded) => {
        if (loaded.revision === revision.current) return;
        setRecoveredFrom(loaded.recoveredFrom);
        if (stable(loaded.config) === stable(savedRef.current)) {
          revision.current = loaded.revision;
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
      listen<{ revision: string }>(CONFIG_CHANGED_EVENT, (event) => {
        if (!revision.current || event.payload?.revision === revision.current) return;
        if (dirtyRef.current) follow();
        else reload();
      }),
    ];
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

export function useLeaders(): Leaders {
  return useContext(LeadersContext);
}
