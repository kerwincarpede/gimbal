import { useEffect, useSyncExternalStore } from "react";
import { useHost } from "../app/platform";
import { useWorkspaces } from "../workspace/useWorkspaces";
import { remember, remembered } from "./storage";
import { leadersProblem } from "./triggers";
import { useLeaders } from "./useLeaders";

const STORAGE_KEY = "gimbal.leaderCuts.autosave";

/** How long Leader Cuts waits after the last edit before saving it. */
export const AUTOSAVE_DELAY_MS = 600;

const listeners = new Set<() => void>();
// Used when storage is unavailable, so the switch still works for this session.
let fallback = true;

function autosaveOn(): boolean {
  const stored = remembered(STORAGE_KEY);
  return stored === null ? fallback : stored !== "off";
}

function setAutosave(on: boolean) {
  fallback = on;
  remember(STORAGE_KEY, on ? "on" : "off");
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Whether Leader Cuts saves each change on its own, remembered on this computer. On until someone turns it off. */
export function useAutosave(): [boolean, (on: boolean) => void] {
  return [useSyncExternalStore(subscribe, autosaveOn), setAutosave];
}

// How many save statuses are on screen; while one shows, it says what blocks autosave instead of the save bar.
let statuses = 0;
const statusListeners = new Set<() => void>();

function subscribeStatus(listener: () => void) {
  statusListeners.add(listener);
  return () => statusListeners.delete(listener);
}

function countStatus(change: number) {
  statuses += change;
  for (const listener of statusListeners) listener();
}

/** Marks the autosave status as on screen while the calling component is mounted. */
export function useShowsStatus() {
  useEffect(() => {
    countStatus(1);
    return () => countStatus(-1);
  }, []);
}

/** Whether an autosave status is on screen, such as under Leader Cuts' Save changes automatically switch. */
export function useStatusShown(): boolean {
  return useSyncExternalStore(subscribeStatus, () => statuses > 0);
}

/** What stops Leader Cuts' changes from being saved, if anything. */
export interface SaveBlock {
  /** A problem with the edits, such as two leaders on one key. */
  problem: string | null;
  /** The reason to show: an outside change, a failed save or the problem. */
  reason: string | null;
}

/** What blocks saving the current edits: an outside change, a failed save, or a problem with the edits. */
export function useSaveBlock(): SaveBlock {
  const { platform } = useHost();
  const { profiles } = useWorkspaces();
  const { config, changedOutside, error } = useLeaders();
  const problem = config ? leadersProblem(config.leaders, platform, profiles) : null;
  const reason = changedOutside
    ? "The configuration changed outside Gimbal. Reload to get the latest, then make your changes again."
    : error ?? problem;
  return { problem, reason };
}
