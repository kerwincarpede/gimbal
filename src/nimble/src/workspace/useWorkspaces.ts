import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { CONFIG_CHANGED_EVENT } from "../runtime/api";
import { workspace, type Profile, type WorkspaceConfig, type WorkspaceSnapshot } from "./api";
import { profileProblem } from "./profile";

/** Changes the profiles; it runs against the latest saved list. */
export type ProfilesChange = (profiles: Profile[]) => Profile[];

export type SaveState =
  | { state: "saved" }
  | { state: "saving" }
  | { state: "waiting"; problem: string }
  | { state: "failed"; message: string };

export interface Workspaces {
  snapshot: WorkspaceSnapshot | null;
  /** The profiles as shown: the saved ones with any edit not saved yet. */
  profiles: Profile[];
  error: string | null;
  save: SaveState;
  /** Applies a change at once and saves it; `quiet` waits for typing to pause. */
  change: (change: ProfilesChange, options?: { quiet?: boolean }) => void;
  reload: () => Promise<WorkspaceSnapshot | null>;
}

const QUIET_MS = 450;

/**
 * Workspace profiles, saved as you go. Changes queue in order and each save
 * names the revision the previous one produced; a change that would save an
 * invalid profile waits, shown, until it is fixed.
 */
export function useWorkspaceStore(): Workspaces {
  const [snapshot, setSnapshot] = useState<WorkspaceSnapshot | null>(null);
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [save, setSave] = useState<SaveState>({ state: "saved" });
  const failed = useRef(false);
  useEffect(() => {
    failed.current = save.state === "failed";
  }, [save]);
  const latest = useRef<WorkspaceSnapshot | null>(null);
  const shown = useRef<Profile[]>([]);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const busy = useRef(false);
  const again = useRef(false);
  // The flush after a save that overlapped another edit; set once flush exists.
  const flushAgain = useRef<() => void>(() => {});

  const adopt = useCallback((next: WorkspaceSnapshot) => {
    latest.current = next;
    shown.current = next.config.profiles;
    setSnapshot(next);
    setProfiles(next.config.profiles);
    setError(null);
  }, []);

  const reload = useCallback(async () => {
    try {
      const next = await workspace({ kind: "load" });
      // Edits not saved yet stay on screen. When only another part of the
      // file changed (a Leader Cuts save), they carry on against its revision.
      const clean = shown.current === latest.current?.config.profiles;
      // A file readable again ends a refused save: with nothing left to
      // save it is simply saved, and edits still on screen try again.
      const readable = !next.recoveredFrom;
      if (!busy.current && !timer.current && (clean || !latest.current)) {
        adopt(next);
        if (readable) setSave((current) => (current.state === "failed" ? { state: "saved" } : current));
      } else if (latest.current && next.folder === latest.current.folder && JSON.stringify(next.config.profiles) === JSON.stringify(latest.current.config.profiles)) {
        latest.current = { ...next, config: latest.current.config };
        setSnapshot(latest.current);
        if (readable && failed.current) flushAgain.current();
      }
      return next;
    } catch (reason) {
      setError(String(reason));
      return null;
    }
  }, [adopt]);

  const flush = useCallback(async () => {
    timer.current = undefined;
    if (busy.current) {
      again.current = true;
      return;
    }
    const base = latest.current;
    if (!base) return;
    const next = shown.current;
    if (next === base.config.profiles) {
      setSave({ state: "saved" });
      return;
    }
    const problem = next
      .filter((profile) => !base.config.profiles.includes(profile))
      .map(profileProblem)
      .find(Boolean);
    if (problem) {
      setSave({ state: "waiting", problem });
      return;
    }
    busy.current = true;
    setSave({ state: "saving" });
    const config: WorkspaceConfig = { profiles: next };
    try {
      const saved = await workspace({ kind: "save", config, folder: base.folder, basedOn: base.revision });
      latest.current = saved;
      setSnapshot(saved);
      if (shown.current === next) {
        shown.current = saved.config.profiles;
        setProfiles(saved.config.profiles);
      }
      setSave({ state: "saved" });
    } catch (reason) {
      setSave({ state: "failed", message: String(reason) });
      // The file may have changed outside Nimble: start again from it.
      const fresh = await workspace({ kind: "load" }).catch(() => null);
      if (fresh) adopt(fresh);
    } finally {
      busy.current = false;
    }
    if (again.current) {
      again.current = false;
      flushAgain.current();
    }
  }, [adopt]);

  useEffect(() => {
    flushAgain.current = () => void flush();
  }, [flush]);

  const change = useCallback(
    (apply: ProfilesChange, options: { quiet?: boolean } = {}) => {
      const next = apply(shown.current);
      shown.current = next;
      setProfiles(next);
      clearTimeout(timer.current);
      if (options.quiet) {
        timer.current = setTimeout(() => void flush(), QUIET_MS);
        setSave((current) => (current.state === "saving" ? current : { state: "saving" }));
      } else {
        timer.current = undefined;
        void flush();
      }
    },
    [flush],
  );

  useEffect(() => {
    void Promise.resolve().then(reload);
    const stop = listen<{ revision: string }>(CONFIG_CHANGED_EVENT, (event) => {
      if (event.payload?.revision !== latest.current?.revision) void reload();
    });
    const focus = () => void reload();
    window.addEventListener("focus", focus);
    return () => {
      clearTimeout(timer.current);
      window.removeEventListener("focus", focus);
      void stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, [reload]);

  return { snapshot, profiles, error, save, change, reload };
}

export const WorkspacesContext = createContext<Workspaces>({
  snapshot: null,
  profiles: [],
  error: null,
  save: { state: "saved" },
  change: () => {},
  reload: async () => null,
});

/**
 * Whether workspace edits have settled, so the file may be opened in an
 * editor or replaced. A refused save counts as settled: nothing can save
 * until the file is fixed, and an editor is how to fix it.
 */
export function workspacesSettled(save: SaveState): boolean {
  return save.state === "saved" || save.state === "failed";
}

/** The window's workspace profiles, shared by every page. */
export function useWorkspaces(): Workspaces {
  return useContext(WorkspacesContext);
}
