import { useEffect, useSyncExternalStore } from "react";
import { useHost } from "../app/platform";
import { useWorkspaces } from "../workspace/useWorkspaces";
import { saveSetting, setting, subscribeSettings } from "../runtime/settingStore";
import { leadersProblem } from "./triggers";
import { useLeaders } from "./useLeaders";

/** How long Leader Cuts waits after the last edit before saving it. */
export const AUTOSAVE_DELAY_MS = 600;

function autosaveOn(): boolean {
  return setting("autosave") !== false;
}

function setAutosave(on: boolean) {
  // A failed save puts the switch back.
  saveSetting("autosave", on).catch(() => {});
}

/** Whether Leader Cuts saves each change on its own, kept in settings.toml. On until someone turns it off. */
export function useAutosave(): [boolean, (on: boolean) => void] {
  return [useSyncExternalStore(subscribeSettings, autosaveOn), setAutosave];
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

/** Whether an autosave warning area is on screen, such as in Leader Cuts' leaders column. */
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
    ? "The configuration changed outside Nimble. Reload to get the latest, then make your changes again."
    : error ?? problem;
  return { problem, reason };
}
