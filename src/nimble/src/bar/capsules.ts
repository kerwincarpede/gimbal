import type { PresetGroup } from "./preset";

/** Which capsule a reading joins when capsules are grouped, as in the studio. */
const KIND: Record<string, string> = {
  frontApp: "app",
  ai: "ai",
  cpu: "system",
  memory: "system",
  cup: "device",
  battery: "device",
  volume: "device",
  clock: "clock",
};

/**
 * Splits one side's readings into capsules. Grouped and Tabs put neighbouring
 * readings of a kind together, Single gives each its own capsule, and Tray puts
 * the whole side in one.
 */
export function capsuleGroups(ids: string[], group: PresetGroup): string[][] {
  if (!ids.length) return [];
  if (group === "tray") return [ids];
  if (group === "separate") return ids.map((id) => [id]);
  const groups: string[][] = [];
  let previous: string | undefined;
  for (const id of ids) {
    const kind = KIND[id] ?? id;
    if (kind === previous) groups[groups.length - 1].push(id);
    else groups.push([id]);
    previous = kind;
  }
  return groups;
}
