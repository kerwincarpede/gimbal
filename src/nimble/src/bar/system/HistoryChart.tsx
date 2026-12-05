import { useId, useState, type KeyboardEvent, type PointerEvent } from "react";
import { cpuHistoryPlot, SAMPLE_SECONDS } from "./history";

interface Props {
  /** What the chart shows, such as "CPU use over the last minute". */
  label: string;
  /** Percentages of the fixed scale, oldest first, two seconds apart. */
  samples: number[];
  /** Labels for the fixed scale from the top down: "100%" and "50%", or "32 GB". */
  scale: string[];
  /** "cpu" draws the studio's gradient and per-half gridlines; "memory" a flat area and a dot at now. */
  variant?: "cpu" | "memory";
  /** The text under the chart's right end, after "now". */
  caption?: string;
  /** A sample's value in words, such as "41%" or "19.5 GB". */
  describe: (percent: number) => string;
  /** Draws the average as a dashed line and labels the peak. */
  marks?: boolean;
}

function ago(index: number, count: number) {
  const seconds = (count - 1 - index) * SAMPLE_SECONDS;
  return seconds === 0 ? "now" : `${seconds} s ago`;
}

/**
 * A last-minute history on a fixed 0–100% scale with labelled axes. Missing
 * history is left blank. Focus it and use the arrow keys, or point at it, to
 * read a sample.
 */
export function HistoryChart({ label, samples, scale, describe, marks = false, variant = "cpu", caption }: Props) {
  const readoutId = useId();
  const gradient = `chart${useId().replace(/\W/g, "")}`;
  const plot = cpuHistoryPlot(samples, 100);
  const [picked, setPicked] = useState<number | null>(null);
  const count = plot?.points.length ?? 0;
  const selected = picked === null || count === 0 ? null : Math.min(picked, count - 1);
  const shown = samples.slice(samples.length - count);
  const readout = selected === null ? null : `${ago(selected, count)}: ${describe(shown[selected])}`;

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (count === 0) return;
    const from = selected ?? count - 1;
    const next = event.key === "ArrowLeft" || event.key === "ArrowDown" ? from - 1
      : event.key === "ArrowRight" || event.key === "ArrowUp" ? from + 1
        : event.key === "Home" ? 0
          : event.key === "End" ? count - 1
            : null;
    if (next === null) return;
    event.preventDefault();
    setPicked(Math.max(0, Math.min(count - 1, next)));
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!plot) return;
    const bounds = event.currentTarget.getBoundingClientRect();
    if (bounds.width <= 0) return;
    const x = 120 * (event.clientX - bounds.left) / bounds.width;
    const nearest = plot.points.reduce((best, [pointX], index) =>
      Math.abs(pointX - x) < Math.abs(plot.points[best][0] - x) ? index : best, 0);
    setPicked(nearest);
  };
  const point = selected === null || !plot ? null : plot.points[selected];

  const peakIndex = plot ? shown.lastIndexOf(plot.peak) : -1;
  const peak = plot && peakIndex >= 0 ? plot.points[peakIndex] : null;
  const last = plot ? plot.points[plot.points.length - 1] : null;
  // The gridlines sit at 100% and 50% of the fixed scale.
  const half = 98 - 0.96 * 50;

  return (
    <div className="bar-system-history" data-variant={variant}>
      <div className="bar-system-axis-y" aria-hidden="true">
        {scale.map((text, index) => <span key={text} style={{ top: `${index === 0 ? 2 : half}%` }} data-level={index}>{text}</span>)}
      </div>
      <div className="bar-system-chart-frame" role="slider" tabIndex={count ? 0 : -1} aria-label={`Inspect ${label}`}
        aria-valuemin={0} aria-valuemax={Math.max(0, count - 1)} aria-valuenow={selected ?? Math.max(0, count - 1)}
        aria-valuetext={readout ?? (count ? `now: ${describe(shown[count - 1])}` : "No samples yet")}
        aria-describedby={readoutId} aria-disabled={count === 0 || undefined}
        onKeyDown={onKeyDown} onFocus={() => { if (count && picked === null) setPicked(count - 1); }}
        onBlur={() => setPicked(null)} onPointerMove={onPointerMove} onPointerLeave={() => setPicked(null)}>
        <svg className="bar-system-chart" role="img" aria-label={label} viewBox="0 0 120 100" preserveAspectRatio="none">
          <defs>
            <linearGradient id={`${gradient}-fill`} x1="0" y1="0" x2="0" y2="1">
              <stop className="bar-system-fill-top" offset="0" />
              <stop className="bar-system-fill-bottom" offset="1" />
            </linearGradient>
            <linearGradient id={`${gradient}-stroke`} gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="0" y2="100">
              <stop className="bar-system-stroke-top" offset="0" />
              <stop className="bar-system-stroke-mid" offset="0.5" />
              <stop className="bar-system-stroke-bottom" offset="1" />
            </linearGradient>
          </defs>
          <line className="bar-system-grid" x1="0" x2="120" y1="2" y2="2" vectorEffect="non-scaling-stroke" />
          {variant === "cpu" && <line className="bar-system-grid" x1="0" x2="120" y1={half} y2={half} vectorEffect="non-scaling-stroke" />}
          <line className="bar-system-base" x1="0" x2="120" y1="98" y2="98" vectorEffect="non-scaling-stroke" />
          {plot && <>
            <polygon points={plot.fill} fill={`url(#${gradient}-fill)`} />
            <polyline points={plot.stroke} stroke={`url(#${gradient}-stroke)`} vectorEffect="non-scaling-stroke" />
            {marks && variant === "cpu" && <line className="bar-system-average" x1="0" x2="120" y1={98 - 0.96 * plot.average} y2={98 - 0.96 * plot.average} vectorEffect="non-scaling-stroke" />}
            {point && <line className="bar-system-pick" x1={point[0]} x2={point[0]} y1="0" y2="100" vectorEffect="non-scaling-stroke" />}
          </>}
        </svg>
        {marks && peak && plot && (
          <span className="bar-system-peak" aria-hidden="true" data-end={peak[0] > 84 || undefined}
            style={{ left: `${peak[0] / 1.2}%`, top: `${peak[1]}%` }}>
            <i />peak {describe(plot.peak)}
          </span>
        )}
        {variant === "memory" && last && <i className="bar-system-now" aria-hidden="true" style={{ left: `${last[0] / 1.2}%`, top: `${last[1]}%` }} />}
      </div>
      <div className="bar-system-axis-x" aria-hidden="true"><span>1 min ago</span><span>now{caption ? ` · ${caption}` : ""}</span></div>
      <p id={readoutId} className="bar-system-readout" aria-live="polite">{readout}</p>
    </div>
  );
}
