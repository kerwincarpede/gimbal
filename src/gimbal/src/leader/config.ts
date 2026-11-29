import type { ConfigSnapshot } from "../runtime/types";
import { DEFAULT_HOLD_MS, defaultLeaderConfig, type LeaderConfig, type LeaderTrigger } from "./types";

interface StoredConfig extends Partial<LeaderConfig> {
  rootShortcut?: string | null;
}

/** Reads the leader namespace, including the root shortcut in older files. */
export function leaderConfigOf(snapshot: ConfigSnapshot, defaultTrigger?: LeaderTrigger | null): LeaderConfig {
  const { rootShortcut, triggers, ...saved } = (snapshot.document.namespaces.leader ?? {}) as StoredConfig;
  const legacyTrigger: LeaderTrigger | null = rootShortcut
    ? { key: rootShortcut, mode: "shortcut", path: [], holdMs: DEFAULT_HOLD_MS }
    : null;
  const initial = legacyTrigger ?? defaultTrigger;
  return { ...defaultLeaderConfig(), ...saved, triggers: triggers ?? (initial ? [initial] : []) };
}
