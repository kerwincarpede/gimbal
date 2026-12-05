import { useCallback, useEffect, useState } from "react";
import { setTextScale, stepTextScale, textScale, TEXT_SCALE, type TextSizeStep } from "./textSize";

export interface TextSize {
  scale: number;
  set: (scale: number) => Promise<boolean>;
  step: (step: TextSizeStep) => Promise<boolean>;
}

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
