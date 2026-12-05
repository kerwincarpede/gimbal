export function tabIds(id: string, value: string): { tab: string; panel: string } {
  return { tab: `${id}-tab-${value}`, panel: `${id}-${value}` };
}
