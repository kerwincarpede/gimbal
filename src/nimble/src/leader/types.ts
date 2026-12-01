import type { Action } from "../runtime/types";

/** Mirrors `HelpMode` in src-tauri/src/leader/model.rs. */
export type HelpMode = "delayed" | "always" | "never";

/** Mirrors `WorkspaceMode` in src-tauri/src/leader/model.rs. */
export type WorkspaceMode = "activate" | "switch" | "restore";

/** Mirrors `BenchRun` in src-tauri/src/leader/model.rs. */
export type BenchRun = "back" | "reapply";

/** Mirrors `MenuItem` in src-tauri/src/leader/model.rs. */
export type MenuItem = { autoLabel?: boolean } & (
  | { type: "action"; key: string; action: Action }
  | { type: "workspace"; key: string; label: string; profileId: string; mode: WorkspaceMode }
  | { type: "bench"; key: string; label: string; run: BenchRun }
  | { type: "submenu"; key: string; label: string; items: MenuItem[] });

/** Mirrors `TriggerMode` in src-tauri/src/leader/model.rs. */
export type TriggerMode = "shortcut" | "tap" | "hold" | "hyper";

/** Mirrors `Trigger` in src-tauri/src/leader/model.rs. An empty key is not recorded yet. */
export interface Trigger {
  key: string;
  mode: TriggerMode;
  holdMs: number;
}

/** Mirrors `Leader` in src-tauri/src/leader/model.rs: one key and its own menu. */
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

/** Mirrors `LeaderConfig` in src-tauri/src/leader/model.rs. */
export interface LeaderConfig {
  leaders: Leader[];
}

/** Mirrors `Loaded` in src-tauri/src/leader/mod.rs. */
export interface LoadedConfig {
  config: LeaderConfig;
  revision: string;
  recoveredFrom: string | null;
}

/** Mirrors `Activation` in src-tauri/src/leader/mod.rs: the leader the overlay opens on. */
export interface Activation {
  leader: Leader;
  revision: string;
  path: string[];
}

/** Mirrors `PortalStatus` in src-tauri/src/leader/portal.rs. */
export type PortalStatus = { state: "notUsed" } | { state: "pending" } | { state: "bound" } | { state: "unavailable"; reason: string };

/** Which physical key acts as Hyper on macOS. Mirrors `HyperKey` in src-tauri/src/leader/hyper.rs. */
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

/** Action performed on a quick solo press of the Hyper key. Mirrors `QuickPress` in src-tauri/src/leader/hyper.rs. */
export type HyperQuickPress = "none" | "escape" | "capsLock";

/** Editable Hyper key settings on this computer. Mirrors `HyperConfig` in src-tauri/src/leader/hyper.rs. */
export interface HyperConfig {
  enabled: boolean;
  key: HyperKey;
  quickPress: HyperQuickPress;
  includeShift: boolean;
  secureInput: boolean;
}

/** Hyper key state on this computer. Mirrors `HyperStatus` in src-tauri/src/leader/hyper.rs. */
export interface HyperStatus {
  /** Only macOS can remap a key to Hyper. */
  supported: boolean;
  /** Turned on for this computer. */
  enabled: boolean;
  /** Selected trigger key; defaults to Caps Lock on older payloads. */
  key?: HyperKey;
  /** Quick solo press action; defaults to Does Nothing on older payloads. */
  quickPress?: HyperQuickPress;
  /** Whether Shift is included in the Hyper modifier chord. */
  includeShift?: boolean;
  /** Whether Secure Input Compatibility (via Right Control) is enabled. */
  secureInput?: boolean;
  /** Hyper is remapped and active right now. */
  active: boolean;
  error: string | null;
}

/** Mirrors `LeaderStatus` in src-tauri/src/leader/mod.rs. */
export interface LeaderStatus {
  defaultTrigger?: { key: string; mode: TriggerMode; holdMs: number } | null;
  error: string | null;
  suggestions: string[];
  nativeInput: boolean;
  nativeError?: string | null;
  portal: PortalStatus;
  /** Missing from older backends and test doubles: treated as unsupported. */
  hyper?: HyperStatus;
}

let counter = 0;

/** A new leader ID, unique within this session and across saved files. */
export function newLeaderId(): string {
  counter += 1;
  return `leader-${Date.now().toString(36)}-${counter}`;
}

/** A leader with trimmed optional description in the backend's canonical field order. */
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

/** A new leader with no key yet and an empty menu. */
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
