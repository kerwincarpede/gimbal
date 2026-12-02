import type { CSSProperties } from "react";
import { markColor, radius, type HighlightRect, type HighlightSettings, type HighlightState } from "./highlight";
import "./focus.css";

interface Props {
  settings: HighlightSettings;
  /** The focused window, in this surface's pixels. */
  rect: HighlightRect;
  deskColor: string | null;
  signal: HighlightState["signal"];
  platform: string;
  /** No compositor: no glow, no see-through. */
  solid?: boolean;
  /** Changes on each focus change, so Flash plays again. */
  serial?: number;
  /** The window is being dragged or resized: the mark keeps up instead of gliding. */
  moving?: boolean;
  /**
   * The mark's own window: the mark fills it, this far in from each edge,
   * so it follows the window's size without the page drawing again.
   */
  fill?: number;
}

/** How far the mark's box sits from the window's edge: outside, centred on it, or inside. */
function offset(settings: HighlightSettings): number {
  if (settings.placement === "outside") return settings.width;
  if (settings.placement === "center") return settings.width / 2;
  return 0;
}

/**
 * The mark around the focused window, drawn the same in the overlay and in
 * Focus's preview. Every look is CSS on one box.
 */
export default function Mark({ settings, rect, deskColor, signal, platform, solid = false, serial = 0, moving = false, fill }: Props) {
  if (settings.mark === "none") return null;
  const out = offset(settings);
  const r = radius(settings, platform);
  const paused = settings.signals && signal === "paused";
  const box: CSSProperties = fill === undefined
    ? { left: rect.x - out, top: rect.y - out, width: rect.width + out * 2, height: rect.height + out * 2 }
    : { left: fill - out, top: fill - out, right: fill - out, bottom: fill - out };
  const style = {
    ...box,
    "--hl-color": markColor(settings, deskColor, signal),
    "--hl-w": `${settings.width}px`,
    "--hl-r": `${r + out}px`,
    "--hl-o": solid ? 1 : settings.opacity / 100,
    "--hl-blend": solid ? 0 : settings.blend / 100,
  } as CSSProperties;
  const className = [
    "hl-mark",
    `hl-${settings.mark}`,
    `hl-${settings.motion}`,
    paused ? "hl-paused" : "",
    signal === "leader" && settings.signals ? "hl-leader" : "",
    solid ? "hl-solid" : "",
    moving ? "hl-moving" : "",
  ].filter(Boolean).join(" ");
  return (
    <div key={settings.motion === "flash" ? serial : undefined} className={className} style={style} data-testid="highlight-mark" aria-hidden="true">
      {settings.mark === "corners" && (
        <>
          <span className="hl-c tl" />
          <span className="hl-c tr" />
          <span className="hl-c bl" />
          <span className="hl-c br" />
        </>
      )}
      {settings.mark === "tag" && <span className="hl-tab" />}
    </div>
  );
}

interface DimProps {
  settings: HighlightSettings;
  /** The focused window, or null when it is on another display: then the whole surface dims. */
  rect: HighlightRect | null;
  platform: string;
}

/**
 * Dims everything but the focused window by `dimOthers`. Drawn below the
 * mark, so the mark stays bright over the window's edge.
 */
export function Dim({ settings, rect, platform }: DimProps) {
  if (settings.dimOthers <= 0) return null;
  const style = {
    "--hl-dim": settings.dimOthers / 100,
    ...(rect
      ? { left: rect.x, top: rect.y, width: rect.width, height: rect.height, borderRadius: radius(settings, platform) }
      : {}),
  } as CSSProperties;
  return <div className={rect ? "hl-dimming" : "hl-dimming hl-dim-all"} style={style} data-testid="highlight-dim" aria-hidden="true" />;
}
