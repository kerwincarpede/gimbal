import type { ReactNode } from "react";
import type { GlyphShape, Profile } from "./api";
import { colourOf, glyphOf } from "./profile";

const SHAPES: Record<GlyphShape, ReactNode> = {
  ring: <circle cx="10" cy="10" r="5.5" />,
  square: <rect x="5" y="5" width="10" height="10" rx="1.5" />,
  tri: <path d="M10 4.5l6 10.5H4z" />,
  diamond: <path d="M10 3.5l6.5 6.5-6.5 6.5-6.5-6.5z" />,
  bars: <path d="M5 6.5h10M5 10h10M5 13.5h6" />,
  cross: <path d="M10 4v12M4 10h12" />,
};

/** A glyph shape on its own, for the shape picker. */
export function Glyph({ shape }: { shape: GlyphShape }) {
  return <svg viewBox="0 0 20 20" className="gl" aria-hidden="true">{SHAPES[shape]}</svg>;
}

/** A workspace's colour plate and shape. Decorative: its name is beside it. */
export default function Plate({ profile, size }: { profile: Pick<Profile, "id" | "color" | "glyph">; size?: "sm" | "lg" }) {
  return (
    <span className={`plate c${colourOf(profile)}${size ? ` ${size}` : ""}`} aria-hidden="true">
      <Glyph shape={glyphOf(profile)} />
    </span>
  );
}
