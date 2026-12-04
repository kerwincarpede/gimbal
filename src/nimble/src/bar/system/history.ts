// Match the sampler's two-second intervals over the last minute.
export const SAMPLES = 30;
export const SAMPLE_SECONDS = 2;

/**
 * Places the newest point at the right edge, including during the first
 * minute. `fixedCeiling` fixes the scale; otherwise it follows the peak.
 */
export function cpuHistoryPlot(history: number[], fixedCeiling?: number) {
  const samples = history.slice(-SAMPLES);
  if (samples.length === 0) return null;

  const peak = Math.max(...samples);
  const average = Math.round(samples.reduce((sum, percent) => sum + percent, 0) / samples.length);
  const ceiling = fixedCeiling ?? Math.max(25, Math.ceil(peak / 25) * 25);
  const firstX = (SAMPLES - samples.length) * 4 + 2;
  const points = samples.map((percent, index) => [
    firstX + index * 4,
    98 - 96 * percent / ceiling,
  ]);
  const [lastX, lastY] = points[points.length - 1];
  const line = points.length === 1 ? [[lastX - 3, lastY], ...points] : points;
  const stroke = line.map((point) => point.join(",")).join(" ");
  return {
    average,
    peak,
    ceiling,
    /** Each sample's position in the 120 × 100 view box, oldest first. */
    points,
    stroke,
    fill: `${line[0][0]},100 ${stroke} ${lastX},100`,
  };
}
