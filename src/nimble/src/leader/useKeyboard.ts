import { useState } from "react";
import type { Platform } from "../runtime/types";
import { keyboardFor, type Keyboard } from "./layout";
import { remember, remembered } from "./storage";

const STORAGE_KEY = "nimble.leaderCuts.keyboard";

/** One keyboard preference shared by leaders and Hyper shortcuts on this computer. Full size until someone picks another. */
export function useKeyboard(platform: Platform): [Keyboard, (keyboard: Keyboard) => void] {
  const [keyboard, setKeyboard] = useState(() => keyboardFor(platform, remembered(STORAGE_KEY)));
  const choose = (next: Keyboard) => {
    setKeyboard(next);
    remember(STORAGE_KEY, next);
  };
  return [keyboardFor(platform, keyboard), choose];
}
