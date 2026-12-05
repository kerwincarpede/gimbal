import type { PresetGroup } from "./preset";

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
