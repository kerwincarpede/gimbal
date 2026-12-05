export function seconds(ms: number): string {
  return `${(ms / 1000).toFixed(ms % 100 ? 2 : 1)} s`;
}
