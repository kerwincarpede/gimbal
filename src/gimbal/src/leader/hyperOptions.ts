import type { HyperConfig, HyperKey, HyperQuickPress, HyperStatus } from "./types";

/** Every physical key Gimbal can remap as a Hyper key on macOS. */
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
export function hyperKeyLabel(key: HyperKey): string {
  return HYPER_KEYS.find((item) => item.value === key)?.label ?? "Caps Lock (⇪)";
}

/** KeyboardMap slot code for a Hyper trigger key, such as `CapsLock` or `AltRight`. */
export function hyperKeySlotCode(key: HyperKey): string {
  return HYPER_KEYS.find((item) => item.value === key)?.slotCode ?? "CapsLock";
}

/** Modifier glyphs the Hyper key sends when held with another key. */
export function hyperModifiersGlyph(includeShift: boolean): string {
  return includeShift ? "⌃⌥⇧⌘" : "⌃⌥⌘";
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
