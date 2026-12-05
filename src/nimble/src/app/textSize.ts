import { invoke } from "@tauri-apps/api/core";

export const TEXT_SCALE = { min: 85, max: 130, step: 5, initial: 110 };

export type TextSizeStep = "bigger" | "smaller" | "reset";

export function textScale(): Promise<number> {
  return invoke<number>("text_scale");
}

export function setTextScale(scale: number): Promise<number> {
  return invoke<number>("set_text_scale", { scale });
}

export function stepTextScale(step: TextSizeStep): Promise<number> {
  return invoke<number>("step_text_scale", { step });
}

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
