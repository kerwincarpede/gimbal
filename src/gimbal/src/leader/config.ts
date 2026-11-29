import type { ConfigSnapshot } from "../runtime/types";
import { defaultLeaderConfig, type LeaderConfig } from "./types";

/** Reads the `leader` namespace, filling in defaults for a new user. */
export function leaderConfigOf(snapshot: ConfigSnapshot): LeaderConfig {
  const stored = snapshot.document.namespaces.leader as Partial<LeaderConfig> | undefined;
  return { ...defaultLeaderConfig(), ...stored };
}
