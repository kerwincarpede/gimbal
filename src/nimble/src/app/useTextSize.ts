import { useCallback, useEffect, useState } from "react";
import { setTextScale, stepTextScale, textScale, TEXT_SCALE, type TextSizeStep } from "./textSize";

/** The text size on this computer, and ways to change it. */
export interface TextSize {
  /** The saved size, in percent. */
  scale: number;
  /** Saves a size. Resolves to false when it could not be saved. */
  set: (scale: number) => Promise<boolean>;
  /** A step bigger, smaller or back to the default. */
  step: (step: TextSizeStep) => Promise<boolean>;
}

/** Reads the text size once and keeps it as the slider and the keys change it. */
export function useTextSize(): TextSize {
  const [scale, setScale] = useState(TEXT_SCALE.initial);
  useEffect(() => {
    textScale().then(setScale).catch(() => {});
  }, []);
  const set = useCallback(
    (next: number) =>
      setTextScale(next).then(
        (saved) => {
          setScale(saved);
          return true;
        },
        () => false,
      ),
    [],
  );
  const step = useCallback(
    (which: TextSizeStep) =>
      stepTextScale(which).then(
        (saved) => {
          setScale(saved);
          return true;
        },
        () => false,
      ),
    [],
  );
  return { scale, set, step };
}
