/** Seconds as the faders read them: `0.3 s`, `2.0 s`, `0.25 s`. */
export function seconds(ms: number): string {
  return `${(ms / 1000).toFixed(ms % 100 ? 2 : 1)} s`;
}
