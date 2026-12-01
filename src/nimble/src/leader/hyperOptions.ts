import type { HyperConfig, HyperKey, HyperQuickPress, HyperStatus } from "./types";

/** Every physical key Nimble can remap as a Hyper key on macOS. */
export const HYPER_KEYS: readonly { value: HyperKey; label: string; cap: string; slotCode: string }[] = [
  { value: "capsLock", label: "Caps Lock (⇪)", cap: "⇪ Caps Lock", slotCode: "CapsLock" },
  { value: "rightCommand", label: "Right Command (⌘)", cap: "Right ⌘", slotCode: "MetaRight" },
  { value: "rightOption", label: "Right Option (⌥)", cap: "Right ⌥", slotCode: "AltRight" },
  { value: "rightControl", label: "Right Control (⌃)", cap: "Right ⌃", slotCode: "ControlRight" },
  { value: "rightShift", label: "Right Shift (⇧)", cap: "Right ⇧", slotCode: "ShiftRight" },
  { value: "leftControl", label: "Left Control (⌃)", cap: "Left ⌃", slotCode: "ControlLeft" },
  { value: "leftOption", label: "Left Option (⌥)", cap: "Left ⌥", slotCode: "AltLeft" },
  { value: "leftCommand", label: "Left Command (⌘)", cap: "Left ⌘", slotCode: "MetaLeft" },
  { value: "leftShift", label: "Left Shift (⇧)", cap: "Left ⇧", slotCode: "ShiftLeft" },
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

/** Short keycap label for a Hyper trigger key, matching leader keycaps on macOS. */
export function hyperKeyCap(key: HyperKey): string {
  return HYPER_KEYS.find((item) => item.value === key)?.cap ?? "⇪ Caps Lock";
}

/** KeyboardMap slot code for a Hyper trigger key, such as `CapsLock` or `AltRight`. */
export function hyperKeySlotCode(key: HyperKey): string {
  return HYPER_KEYS.find((item) => item.value === key)?.slotCode ?? "CapsLock";
}

/** Modifier glyphs the Hyper key sends when held with another key. */
export function hyperModifiersGlyph(includeShift: boolean): string {
  return includeShift ? "⌃⌥⇧⌘" : "⌃⌥⌘";
}

/** Short description of the configured quick-press action. */
export function hyperQuickPressSummary(quickPress: HyperQuickPress): string {
  if (quickPress === "escape") return "Quick press: Escape";
  if (quickPress === "capsLock") return "Quick press: Caps Lock";
  return "No quick press";
}

/** One-line summary of the Hyper chord and quick press for the leaders list. */
export function hyperSummary(status: HyperStatus): string {
  const config = hyperConfigFromStatus(status);
  return `${hyperModifiersGlyph(config.includeShift)} · ${hyperQuickPressSummary(config.quickPress)}`;
}

/** Why an enabled Hyper key needs attention, or null when it is active. */
export function hyperAttentionReason(status: HyperStatus, nativeInput: boolean): string | null {
  if (status.error) return status.error;
  if (!status.active) return nativeInput ? "Hyper key is not active yet." : "Needs Accessibility and Input Monitoring.";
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
