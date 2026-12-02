/** The ids that tie a tab to its panel: Segmented's `tablist` gives each tab `tab` and points it at `panel`. */
export function tabIds(id: string, value: string): { tab: string; panel: string } {
  return { tab: `${id}-tab-${value}`, panel: `${id}-${value}` };
}
