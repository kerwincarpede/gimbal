import type { ManagementStatus, NamedWorkspace } from "../api";
import type { NotConnected } from "./remembered";

export type Attention =
  | { kind: "keys"; text: string }
  | { kind: "name"; text: string; workspace: string }
  | { kind: "away"; text: string; display: string }
  | { kind: "events"; text: string };

export function list(names: string[]): string {
  return names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

export function attention(status: ManagementStatus, rows: NamedWorkspace[], away: NotConnected[]): Attention[] {
  const found: Attention[] = [];
  const keyless = rows.filter((row) => !row.keys.length).map((row) => row.name);
  if (keyless.length) found.push({ kind: "keys", text: `${list(keyless)} ${keyless.length === 1 ? "has" : "have"} no keys` });
  const numbered = rows.filter((row) => /^\d+$/.test(row.name.trim())).map((row) => row.name);
  if (numbered.length) found.push({
    kind: "name", workspace: numbered[0],
    text: numbered.length === 1 ? `Workspace ${numbered[0]} has no name yet` : `Workspaces ${list(numbered)} have no names yet`,
  });
  for (const display of away) {
    if (display.workspaces.length) found.push({
      kind: "away", display: display.id,
      text: `${list(display.workspaces)} ${display.workspaces.length === 1 ? "waits" : "wait"} for ${display.name}, which isn't connected`,
    });
  }
  const failed = Object.entries(status.hooks ?? {}).filter(([, result]) => result && !result.ok);
  if (failed.length) found.push({ kind: "events", text: failed.length === 1 ? "An Event failed the last time it ran" : `${failed.length} Events failed the last time they ran` });
  return found;
}
