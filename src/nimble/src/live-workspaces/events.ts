/** Helpers for the Events screen. */

/** The variables every hook runs with, as #102 names them. */
export const HOOK_VARIABLES = ["NIMBLE_FOCUSED_WORKSPACE", "NIMBLE_PREVIOUS_WORKSPACE", "NIMBLE_FOCUSED_APP", "NIMBLE_FOCUSED_BUNDLE_ID"];

/** "2 s ago", "4 min ago", "3 h ago": when a hook last ran. */
export function ago(at: number, now: number): string {
  const seconds = Math.max(0, Math.round((now - at) / 1000));
  if (seconds < 60) return `${seconds} s ago`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  return `${Math.round(minutes / 60)} h ago`;
}
