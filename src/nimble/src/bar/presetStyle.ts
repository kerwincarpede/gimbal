import { presetValues, type StoredPreset } from "./preset";

const FONTS = {
  geist: '"Geist Variable", system-ui, sans-serif',
  inter: '"Inter Variable", "Inter", system-ui, sans-serif',
  sf: 'system-ui, -apple-system, sans-serif',
} as const;

export interface PresetStyle {
  /** CSS custom properties the bar's styles read. */
  style: Record<`--${string}`, string>;
  /** Choices the bar's styles select on. */
  data: Record<`data-${string}`, string | undefined>;
}

const pt = (value: number) => `${value}px`;

/** The active preset as CSS variables and data attributes for the bar's root. */
export function presetStyle(stored: StoredPreset | undefined): PresetStyle {
  const p = presetValues(stored);
  return {
    style: {
      "--cap-h": pt(p.capH),
      "--cap-r": pt(p.capR),
      "--cap-gap": pt(p.gap),
      "--cap-pad": pt(p.capPad),
      "--cap-item-gap": pt(p.itemGap),
      "--cap-inset": pt(p.inset),
      "--cap-edge": pt(p.edge),
      "--panel-r": pt(p.panelR),
      "--sleeve-flare": pt(p.flare),
      "--sleeve-r": pt(p.sleeveR),
      "--sleeve-pad": pt(p.sleevePad),
      "--cam-pad": pt(p.camPad),
      "--ext-h": pt(p.extH),
      "--slot-w": pt(p.slot),
      "--slot-h": pt(p.slotH),
      "--slot-r": pt(p.slotR),
      "--glass-tint": String(p.tint),
      "--glass-rim": String(p.rim),
      "--glass-edge": String(p.edgeA),
      "--glass-shadow": String(p.shadow),
      "--glass-spec": String(p.spec),
      "--panel-tint": String(p.ptint),
      "--bar-ui": FONTS[p.font],
      "--bar-size": pt(p.size),
      "--bar-weight": String(p.weight),
      "--bar-tracking": `${p.tracking}em`,
      "--bar-nums": p.nums === "tabular" ? "tabular-nums" : "proportional-nums",
      "--motion-speed": String(p.speed),
      "--motion-bounce": String(p.bounce),
      "--motion-stagger": `${p.stagger}ms`,
      // Bounce 0 settles without overshoot; 1 matches the studio's spring.
      "--motion-spring": `cubic-bezier(.34, ${(1 + 0.56 * p.bounce).toFixed(2)}, .64, 1)`,
    },
    data: {
      "data-bar-theme": p.theme,
      "data-group": p.group,
      "data-sleeve": p.sleeve,
      "data-ink": p.ink,
      "data-marker": p.cur,
      "data-ws-place": p.wsPlace,
      "data-cap-align": p.capAlign,
      "data-rail-align": p.railAlign,
      "data-dividers": p.dividers ? "" : undefined,
      "data-ext-cam": p.extCam ? "" : undefined,
      "data-open": p.open,
      "data-sweep": p.sweep ? "" : undefined,
      "data-intro": p.intro ? "" : undefined,
    },
  };
}
