import { useId, useState, type KeyboardEvent, type PointerEvent } from "react";
import { cpuHistoryPlot, SAMPLE_SECONDS } from "./history";

interface Props {
  /** What the chart shows, such as "CPU use over the last minute". */
  label: string;
  /** Percentages of the fixed scale, oldest first, two seconds apart. */
  samples: number[];
  /** The labels at the top and bottom of the fixed scale. */
  scale: [top: string, bottom: string];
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
export function HistoryChart({ label, samples, scale, describe, marks = false }: Props) {
  const readoutId = useId();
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

  return (
    <div className="bar-system-history">
      <div className="bar-system-axis-y" aria-hidden="true"><span>{scale[0]}</span><span>{scale[1]}</span></div>
      <div className="bar-system-chart-frame" role="slider" tabIndex={count ? 0 : -1} aria-label={`Inspect ${label}`}
        aria-valuemin={0} aria-valuemax={Math.max(0, count - 1)} aria-valuenow={selected ?? Math.max(0, count - 1)}
        aria-valuetext={readout ?? (count ? `now: ${describe(shown[count - 1])}` : "No samples yet")}
        aria-describedby={readoutId} aria-disabled={count === 0 || undefined}
        onKeyDown={onKeyDown} onFocus={() => { if (count && picked === null) setPicked(count - 1); }}
        onBlur={() => setPicked(null)} onPointerMove={onPointerMove} onPointerLeave={() => setPicked(null)}>
        <svg className="bar-system-chart" role="img" aria-label={label} viewBox="0 0 120 100" preserveAspectRatio="none">
          {plot && <>
            <polygon points={plot.fill} />
            <polyline points={plot.stroke} vectorEffect="non-scaling-stroke" />
            {marks && <line className="bar-system-average" x1="0" x2="120" y1={98 - 0.96 * plot.average} y2={98 - 0.96 * plot.average} vectorEffect="non-scaling-stroke" />}
            {point && <line className="bar-system-pick" x1={point[0]} x2={point[0]} y1="0" y2="100" vectorEffect="non-scaling-stroke" />}
          </>}
        </svg>
        {marks && plot && (
          <span className="bar-system-peak" aria-hidden="true"
            style={{ left: `${plot.points[shown.lastIndexOf(plot.peak)][0] / 1.2}%`, top: `${98 - 0.96 * plot.peak}%` }}>
            peak {describe(plot.peak)}
          </span>
        )}
      </div>
      <div className="bar-system-axis-x" aria-hidden="true"><span>60 s ago</span><span>now</span></div>
      <p id={readoutId} className="bar-system-readout" aria-live="polite">{readout}</p>
    </div>
  );
}
