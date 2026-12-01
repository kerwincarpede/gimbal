import { useId, type CSSProperties } from "react";
import "./nimbleMark.css";

/**
 * What the stray tile is doing while Nimble waits on something, as in the
 * update dialog: `peek` rocks it while looking, `float` hovers it in
 * anticipation, `swap` sends it off and drops a fresh one in, over and over,
 * and `home` sets it into its slot for good.
 */
export type MarkPose = "peek" | "float" | "swap" | "home";

interface Props {
  size?: number;
  /** Lands once when it first appears, as on the first-run welcome. */
  enter?: boolean;
  /** Lands again each time this changes, such as when a workspace finishes launching. */
  cue?: number;
  pose?: MarkPose;
  /** Fills the slot from the bottom, from 0 to 1, such as a download's progress. Shown at 40 px and up. */
  fill?: number | null;
}

/**
 * Nimble's mark: three windows of a layout, the last one tilted just above
 * its slot, almost in place. Drawn in the theme's colours. Decorative.
 */
export default function NimbleMark({ size = 96, enter = false, cue = 0, pose, fill = null }: Props) {
  const clip = `nm${useId().replace(/[^\w-]/g, "")}`;
  // Below 40 px the slot outline and window buttons blur into noise.
  const detail = size >= 40;
  const classes = ["mark", enter || cue > 0 ? "land" : "", pose ? `pose-${pose}` : ""].filter(Boolean).join(" ");
  const level = fill === null ? null : Math.min(1, Math.max(0, fill));
  return (
    // A new key remounts the drawing, which restarts its landing.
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
