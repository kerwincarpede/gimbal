import type { CSSProperties } from "react";
import NimbleMark from "./NimbleMark";
import "./nimbleMark.css";

interface Props {
  /** The mark's size in pixels; the wordmark scales with it. */
  size?: number;
  /** Lands once when it first appears. */
  enter?: boolean;
  /** Lands again each time this changes. */
  cue?: number;
}

/**
 * The mark beside the wordmark "nimble", whose i is dotted with its own
 * stray tile. Read as one image named Nimble.
 */
export default function NimbleLogo({ size = 22, enter = false, cue = 0 }: Props) {
  const land = enter || cue > 0;
  return (
    <span className="logo" role="img" aria-label="Nimble" style={{ "--logo": `${size}px` } as CSSProperties}>
      <NimbleMark size={size} enter={enter} cue={cue} />
      {/* A new key restarts the tittle's landing with the mark's. */}
      <span key={cue} className={`logo-word${land ? " land" : ""}`} aria-hidden="true">
        n<span className="logo-i">ı<i /></span>mble
      </span>
    </span>
  );
}
