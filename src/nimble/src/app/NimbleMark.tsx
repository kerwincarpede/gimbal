import { useId, type CSSProperties } from "react";
import "./nimbleMark.css";

export type MarkPose = "peek" | "float" | "swap" | "home";

interface Props {
  size?: number;
  enter?: boolean;
  cue?: number;
  pose?: MarkPose;
  fill?: number | null;
}

export default function NimbleMark({ size = 96, enter = false, cue = 0, pose, fill = null }: Props) {
  const clip = `nm${useId().replace(/[^\w-]/g, "")}`;
  const detail = size >= 40;
  const classes = ["mark", enter || cue > 0 ? "land" : "", pose ? `pose-${pose}` : ""].filter(Boolean).join(" ");
  const level = fill === null ? null : Math.min(1, Math.max(0, fill));
  return (
    <svg key={cue} className={classes} viewBox="0 0 120 120" width={size} height={size} aria-hidden="true" focusable="false">
      {detail && level !== null && (
        <>
          <clipPath id={clip}>
            <rect x="65.5" y="17.5" width="39" height="37" rx="10" />
          </clipPath>
          <rect className="mark-fill" clipPath={`url(#${clip})`} x="65.5" y="17.5" width="39" height="37" style={{ "--fill": level } as CSSProperties} />
        </>
      )}
      {detail && <rect className="mark-slot" x="65.5" y="17.5" width="39" height="37" rx="10" />}
      <g className="mark-win mark-main">
        <rect x="14" y="16" width="42" height="88" rx="11" />
        {detail && (
          <g className="mark-dots">
            <circle cx="24" cy="26" r="2.6" />
            <circle cx="32" cy="26" r="2.6" />
          </g>
        )}
      </g>
      <rect className="mark-win mark-side" x="64" y="64" width="42" height="40" rx="11" />
      <rect className="mark-stray" x="64" y="16" width="42" height="40" rx="11" />
      {pose === "swap" && <rect className="mark-stray mark-next" x="64" y="16" width="42" height="40" rx="11" />}
    </svg>
  );
}
