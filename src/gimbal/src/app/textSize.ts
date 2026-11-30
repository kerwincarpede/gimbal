import { invoke } from "@tauri-apps/api/core";

/** The text size's range, in percent. Mirrors the constants in src-tauri/src/appearance.rs. */
export const TEXT_SCALE = { min: 85, max: 130, step: 5, initial: 110 };

/** A step from the keyboard. Mirrors `TextSizeStep` in src-tauri/src/appearance.rs. */
export type TextSizeStep = "bigger" | "smaller" | "reset";

/** The text size, as a percentage. */
export function textScale(): Promise<number> {
  return invoke<number>("text_scale");
}

/** Saves the text size and eases the windows to it. Resolves to the size saved. */
export function setTextScale(scale: number): Promise<number> {
  return invoke<number>("set_text_scale", { scale });
}

/** Makes the text a step bigger, smaller or back to the default. Resolves to the size saved. */
export function stepTextScale(step: TextSizeStep): Promise<number> {
  return invoke<number>("step_text_scale", { step });
}

/**
 * The step a key press asks for: ⌘ or Ctrl with +, - or 0. The main
 * window's modifier is ⌘ on macOS and Ctrl elsewhere.
 */
export function textSizeStep(
  event: { key: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean },
  macos: boolean,
): TextSizeStep | null {
  const modifier = macos ? event.metaKey : event.ctrlKey;
  if (!modifier || event.altKey) return null;
  switch (event.key) {
    case "+":
    case "=":
      return "bigger";
    case "-":
    case "_":
      return "smaller";
    case "0":
      return "reset";
    default:
      return null;
  }
}
