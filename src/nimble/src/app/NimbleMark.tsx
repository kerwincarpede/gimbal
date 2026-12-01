import "./nimbleMark.css";

interface Props {
  size?: number;
  /** Lands once when it first appears, as on the first-run welcome. */
  enter?: boolean;
  /** Lands again each time this changes, such as when a workspace finishes launching. */
  cue?: number;
}

/**
 * Nimble's mark: three windows of a layout, the last one tilted just above
 * its slot, almost in place. Drawn in the theme's colours. Decorative.
 */
export default function NimbleMark({ size = 96, enter = false, cue = 0 }: Props) {
  // Below 40 px the slot outline and window buttons blur into noise.
  const detail = size >= 40;
  return (
    // A new key remounts the drawing, which restarts its landing.
    <svg key={cue} className={`mark${enter || cue > 0 ? " land" : ""}`} viewBox="0 0 120 120" width={size} height={size} aria-hidden="true" focusable="false">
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
    </svg>
  );
}
