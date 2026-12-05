import type { CSSProperties } from "react";
import NimbleMark from "./NimbleMark";
import "./nimbleMark.css";

interface Props {
  size?: number;
  enter?: boolean;
  cue?: number;
}

export default function NimbleLogo({ size = 22, enter = false, cue = 0 }: Props) {
  const land = enter || cue > 0;
  return (
    <span className="logo" role="img" aria-label="Nimble" style={{ "--logo": `${size}px` } as CSSProperties}>
      <NimbleMark size={size} enter={enter} cue={cue} />
      <span key={cue} className={`logo-word${land ? " land" : ""}`} aria-hidden="true">
        n<span className="logo-i">ı<i /></span>mble
      </span>
    </span>
  );
}
