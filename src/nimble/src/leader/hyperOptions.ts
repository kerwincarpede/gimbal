import { keyName } from "../app/keys";
import type { Platform } from "../runtime/types";
import type { HyperConfig, HyperKey, HyperQuickPress, HyperStatus, Trigger } from "./types";

/** Every physical key Nimble can use as Hyper. */
export const HYPER_KEYS: readonly { value: HyperKey; label: string; slotCode: string }[] = [
  { value: "capsLock", label: "Caps Lock (⇪)", slotCode: "CapsLock" },
  { value: "rightCommand", label: "Right Command (⌘)", slotCode: "MetaRight" },
  { value: "rightOption", label: "Right Option (⌥)", slotCode: "AltRight" },
  { value: "rightControl", label: "Right Control (⌃)", slotCode: "ControlRight" },
  { value: "rightShift", label: "Right Shift (⇧)", slotCode: "ShiftRight" },
  { value: "leftControl", label: "Left Control (⌃)", slotCode: "ControlLeft" },
  { value: "leftOption", label: "Left Option (⌥)", slotCode: "AltLeft" },
  { value: "leftCommand", label: "Left Command (⌘)", slotCode: "MetaLeft" },
  { value: "leftShift", label: "Left Shift (⇧)", slotCode: "ShiftLeft" },
];

/** Actions available when tapping the Hyper key on its own. */
export const HYPER_QUICK_PRESS_OPTIONS: readonly { value: HyperQuickPress; label: string }[] = [
  { value: "none", label: "Does Nothing" },
  { value: "escape", label: "Escape (⎋)" },
  { value: "capsLock", label: "Caps Lock (⇪)" },
];

/** Human-readable label for a Hyper trigger key, such as `Caps Lock (⇪)`. */
export function hyperKeyLabel(key: HyperKey, platform: Platform = "macos"): string {
  if (platform !== "macos") return hyperKeyCap(key, platform);
  return HYPER_KEYS.find((item) => item.value === key)?.label ?? "Caps Lock (⇪)";
}

/** Short keycap label for a Hyper trigger key, matching leader keycaps. */
export function hyperKeyCap(key: HyperKey, platform: Platform = "macos"): string {
  return keyName(hyperKeySlotCode(key), platform);
}

/** KeyboardMap slot code for a Hyper trigger key, such as `CapsLock` or `AltRight`. */
export function hyperKeySlotCode(key: HyperKey): string {
  return HYPER_KEYS.find((item) => item.value === key)?.slotCode ?? "CapsLock";
}

/** Modifiers the Hyper key sends when held with another key. */
export function hyperModifiersLabel(includeShift: boolean, platform: Platform = "macos"): string {
  if (platform === "macos") return includeShift ? "⌃⌥⇧⌘" : "⌃⌥⌘";
  return `Ctrl+Alt${includeShift ? "+Shift" : ""}+${platform === "windows" ? "Win" : "Super"}`;
}

/** Whether Caps Lock can open its Tap leader on this computer. */
export function capsLockTapAvailable(hyper?: HyperStatus): boolean {
  return !!hyper?.supported && hyper.enabled
    && (hyper.key ?? "capsLock") === "capsLock"
    && (hyper.quickPress ?? "none") === "none";
}

/** Whether Hyper takes a physical key away from a Tap or Hold leader. */
export function hyperTakesKey(config: HyperConfig, trigger: Trigger, platform: Platform): boolean {
  return config.enabled && (trigger.mode === "tap" || trigger.mode === "hold")
    && trigger.key !== "CapsLock"
    && (trigger.key === hyperKeySlotCode(config.key)
      || (platform === "macos" && config.secureInput && trigger.key === "ControlRight"));
}

/** Windows handles these chords as Office shortcuts when Shift is included. */
export const OFFICE_HYPER_KEYS = "W, T, O, P, D, L, X, Y and N";

/** Short description of the configured quick-press action. */
export function hyperQuickPressSummary(quickPress: HyperQuickPress): string {
  if (quickPress === "escape") return "Quick press: Escape";
  if (quickPress === "capsLock") return "Quick press: Caps Lock";
  return "No quick press";
}

/** One-line summary of the Hyper chord and quick press for the leaders list. */
export function hyperSummary(status: HyperStatus, platform: Platform = "macos"): string {
  const config = hyperConfigFromStatus(status);
  return `${hyperModifiersLabel(config.includeShift, platform)} · ${hyperQuickPressSummary(config.quickPress)}`;
}

/** Why an enabled Hyper key needs attention, or null when it is active. */
export function hyperAttentionReason(status: HyperStatus, nativeInput: boolean, platform: Platform = "macos"): string | null {
  if (status.error) return status.error;
  if (!status.active) {
    if (nativeInput) return "Hyper key is not active yet.";
    return platform === "macos" ? "Needs Accessibility and Input Monitoring." : "Keyboard capture is unavailable.";
  }
  return null;
}

/** Extracts editable Hyper settings from status, supplying defaults for older payloads. */
export function hyperConfigFromStatus(status: HyperStatus): HyperConfig {
  return {
    enabled: status.enabled,
    key: status.key ?? "capsLock",
    quickPress: status.quickPress ?? "none",
    includeShift: status.includeShift ?? true,
    secureInput: status.secureInput ?? false,
  };
}

/** Whether two Hyper configurations are identical. */
export function hyperConfigEqual(a: HyperConfig, b: HyperConfig): boolean {
  return a.enabled === b.enabled
    && a.key === b.key
    && a.quickPress === b.quickPress
    && a.includeShift === b.includeShift
    && a.secureInput === b.secureInput;
}
