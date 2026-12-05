import type { Action } from "../runtime/types";

export type HelpMode = "delayed" | "always" | "never";

export type WorkspaceMode = "activate" | "switch" | "restore";

export type BenchRun = "back" | "reapply";

export type MenuItem = { autoLabel?: boolean } & (
  | { type: "action"; key: string; action: Action }
  | { type: "workspace"; key: string; label: string; profileId: string; mode: WorkspaceMode }
  | { type: "bench"; key: string; label: string; run: BenchRun }
  | { type: "submenu"; key: string; label: string; items: MenuItem[] });

export type TriggerMode = "shortcut" | "tap" | "hold" | "hyper";

export interface Trigger {
  key: string;
  mode: TriggerMode;
  holdMs: number;
}

export interface Leader {
  id: string;
  name: string;
  description?: string;
  trigger: Trigger;
  helpMode: HelpMode;
  helpDelayMs: number;
  items: MenuItem[];
}

export const DEFAULT_HOLD_MS = 300;
export const DEFAULT_HELP_DELAY_MS = 2000;

export interface LeaderConfig {
  leaders: Leader[];
}

export interface LoadedConfig {
  config: LeaderConfig;
  revision: string;
  recoveredFrom: string | null;
}

export interface Activation {
  leader: Leader;
  revision: string;
  path: string[];
}

export type PortalStatus = { state: "notUsed" } | { state: "pending" } | { state: "bound" } | { state: "unavailable"; reason: string };

export type HyperKey =
  | "capsLock"
  | "rightCommand"
  | "rightOption"
  | "rightControl"
  | "rightShift"
  | "leftControl"
  | "leftOption"
  | "leftCommand"
  | "leftShift";

export type HyperQuickPress = "none" | "escape" | "capsLock";

export interface HyperConfig {
  enabled: boolean;
  key: HyperKey;
  quickPress: HyperQuickPress;
  includeShift: boolean;
  secureInput: boolean;
}

export interface HyperStatus {
  supported: boolean;
  enabled: boolean;
  key?: HyperKey;
  quickPress?: HyperQuickPress;
  includeShift?: boolean;
  secureInput?: boolean;
  active: boolean;
  error: string | null;
}

export interface LeaderStatus {
  defaultTrigger?: { key: string; mode: TriggerMode; holdMs: number } | null;
  error: string | null;
  suggestions: string[];
  nativeInput: boolean;
  nativeError?: string | null;
  portal: PortalStatus;
  hyper?: HyperStatus;
}

let counter = 0;

export function newLeaderId(): string {
  counter += 1;
  return `leader-${Date.now().toString(36)}-${counter}`;
}

export function canonicalLeader(leader: Leader): Leader {
  const description = leader.description?.trim();
  return {
    id: leader.id,
    name: leader.name,
    ...(description ? { description } : {}),
    trigger: { key: leader.trigger.key, mode: leader.trigger.mode, holdMs: leader.trigger.holdMs },
    helpMode: leader.helpMode,
    helpDelayMs: leader.helpDelayMs,
    items: leader.items,
  };
}

export function newLeader(name: string, trigger: Partial<Trigger> = {}): Leader {
  return {
    id: newLeaderId(),
    name,
    trigger: { key: "", mode: "shortcut", holdMs: DEFAULT_HOLD_MS, ...trigger },
    helpMode: "delayed",
    helpDelayMs: DEFAULT_HELP_DELAY_MS,
    items: [],
  };
}
