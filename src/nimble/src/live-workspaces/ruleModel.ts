import type { AppId, Platform } from "../runtime/types";
import type { AppPlacementRule, AppRule, AppRulesSnapshot, InstalledApp, PendingExclusionRelease } from "../workspace/api";

export function rulePlatform(rule: AppRule): Platform | null {
  if (rule.platform) return rule.platform;
  const macos = rule.bundleId !== undefined || rule.appName !== undefined;
  const windows = rule.exe !== undefined || rule.aumid !== undefined;
  const linux = rule.desktopId !== undefined || rule.wmClass !== undefined;
  if (macos && !windows && !linux) return "macos";
  if (windows && !macos && !linux) return "windows";
  if (linux && !macos && !windows) return "linux";
  return null;
}

function sameProgram(rule: string, path: string): boolean {
  const wanted = rule.trim().replace(/\//g, "\\").toLowerCase();
  const target = path.trim().replace(/\//g, "\\").toLowerCase();
  return !!wanted && (wanted === target || (!wanted.includes("\\") && wanted === target.split("\\").pop()));
}

export function ruleNamesApp(rule: AppRule, platform: Platform, app: InstalledApp): boolean {
  if (rulePlatform(rule) !== platform) return false;
  const id = app.app;
  const bundle = rule.bundleId?.trim();
  const name = rule.appName?.trim().toLowerCase();
  const exe = rule.exe?.trim();
  const aumid = rule.aumid?.trim();
  const desktop = rule.desktopId?.trim().replace(/\.desktop$/, "");
  switch (id.kind) {
    case "bundleId": return (!!bundle && bundle === id.id) || (!!name && name === app.name.trim().toLowerCase());
    case "exe": return !!exe && sameProgram(exe, id.path);
    case "aumid": return !!aumid && aumid === id.id.trim();
    case "desktopId": return !!desktop && desktop === id.id.trim().replace(/\.desktop$/, "");
  }
}

export type RuleChoice = "layout" | "float" | "exclude";
export type RuleKind = Exclude<RuleChoice, "layout">;

export const RULE_NAMES: Record<RuleChoice, string> = {
  layout: "Use Workspace layout",
  float: "Float on its Workspace",
  exclude: "Exclude from management",
};

export const SHORT_RULE_NAMES: Record<RuleChoice, string> = {
  layout: "No rule",
  float: "Floats",
  exclude: "Excluded",
};

export const RULE_HINTS: Record<RuleChoice, string> = {
  layout: "Tiles or Accordion, like any app. Same as no rule.",
  float: "Stays where you put it, hides with its Workspace.",
  exclude: "Skips automatic placement. On macOS, you can still send its windows to another Workspace.",
};

export const PLACEMENT: Record<RuleChoice, AppPlacementRule> = {
  layout: "useWorkspaceLayout",
  float: "floatOnWorkspace",
  exclude: "excludeFromManagement",
};

export const CONSEQUENCES: { label: string; cells: Record<RuleChoice, [boolean, string]> }[] = [
  { label: "Tiled", cells: { layout: [true, "Yes"], float: [false, "No"], exclude: [false, "No"] } },
  { label: "Hides with its Workspace", cells: { layout: [true, "Yes"], float: [true, "Yes"], exclude: [false, "No"] } },
  { label: "Send to a Workspace", cells: { layout: [true, "Yes"], float: [true, "Yes"], exclude: [false, "No"] } },
  { label: "Bench opens it", cells: { layout: [true, "Yes"], float: [true, "Yes"], exclude: [true, "Yes"] } },
  { label: "Bench places it", cells: { layout: [true, "Yes"], float: [true, "Keeps size"], exclude: [false, "Not positioned"] } },
  { label: "Status bar shows it", cells: { layout: [true, "Yes"], float: [true, "Yes"], exclude: [true, "App name only"] } },
];

export const MANUAL_KINDS: Record<Platform, { field: ManualField; name: string; hint: string }[]> = {
  macos: [
    { field: "bundleId", name: "Bundle ID", hint: "com.jetbrains.rider" },
    { field: "appName", name: "App name", hint: "Calculator" },
  ],
  windows: [
    { field: "exe", name: "Program (.exe)", hint: "rider64.exe" },
    { field: "aumid", name: "App ID (AUMID)", hint: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App" },
  ],
  linux: [
    { field: "desktopId", name: "Desktop entry ID", hint: "org.gnome.Calculator" },
    { field: "wmClass", name: "Window class", hint: "jetbrains-rider" },
  ],
};

export type ManualField = "bundleId" | "appName" | "exe" | "aumid" | "desktopId" | "wmClass";

export interface RuleRow {
  key: string;
  kind: RuleKind;
  label: string;
  displayName?: string;
  ids: AppRule[];
}

const FIELDS: ManualField[] = ["bundleId", "appName", "exe", "aumid", "desktopId", "wmClass"];

function fields(rule: AppRule): [ManualField, string][] {
  return FIELDS.flatMap((field) => {
    const value = rule[field]?.trim();
    return value ? [[field, value] as [ManualField, string]] : [];
  });
}

export function ruleIdText(rule: AppRule): string {
  return fields(rule).map(([field, value]) =>
    field === "appName" ? `name: ${value}` : field === "wmClass" ? `class: ${value}` : value).join(" · ");
}

export function ruleForApp(app: AppId): AppRule {
  switch (app.kind) {
    case "bundleId": return { bundleId: app.id };
    case "exe": return { exe: app.path };
    case "aumid": return { aumid: app.id };
    case "desktopId": return { desktopId: app.id.replace(/\.desktop$/, "") };
  }
}

export function manualRule(text: string, field: ManualField): AppRule | null {
  const value = field === "desktopId" ? text.trim().replace(/\.desktop$/, "") : text.trim();
  return value ? { [field]: value } : null;
}

export function guessField(text: string, platform: Platform): ManualField {
  const value = text.trim();
  if (platform === "macos") return /^[\w-]+(\.[\w-]+)+$/.test(value) && !/\s/.test(value) ? "bundleId" : "appName";
  if (platform === "windows") return /!/.test(value) && !/\.exe$/i.test(value) ? "aumid" : "exe";
  return /\./.test(value) || !value ? "desktopId" : "wmClass";
}

export function sameRule(left: AppRule, right: AppRule): boolean {
  const a = fields(left);
  const b = fields(right);
  return rulePlatform(left) === rulePlatform(right) && a.length === b.length && a.every(([field, value], index) => {
    const [otherField, other] = b[index];
    if (field !== otherField) return false;
    return field === "appName" || field === "exe" ? value.toLowerCase() === other.toLowerCase() : value === other;
  });
}

function installedName(rule: AppRule, platform: Platform, apps: InstalledApp[] | null): string | undefined {
  return apps?.find((app) => ruleNamesApp(rule, platform, app))?.name;
}

export function bundleIdForName(rule: AppRule, platform: Platform): string | undefined {
  const id = rule.bundleId?.trim();
  const label = rule.label?.trim();
  return platform === "macos" && id && (!label || label === id) ? id : undefined;
}

export function catalogBundleName(id: string, apps: InstalledApp[]): string | undefined {
  return apps.find((app) => app.app.kind === "bundleId" && app.app.id === id)?.name;
}

export function rowName(row: RuleRow): string {
  return row.displayName ?? row.label;
}

export function ruleName(rule: AppRule, platform: Platform, apps: InstalledApp[] | null): string {
  return rule.label?.trim() || installedName(rule, platform, apps) || rule.appName?.trim() || ruleIdText(rule);
}

export function ruleRows(snapshot: Pick<AppRulesSnapshot, "float" | "exclude">, platform: Platform, apps: InstalledApp[] | null): RuleRow[] {
  const rows: RuleRow[] = [];
  for (const kind of ["float", "exclude"] as const) {
    for (const rule of snapshot[kind]) {
      if (rulePlatform(rule) !== platform || !fields(rule).length) continue;
      const label = ruleName(rule, platform, apps);
      const key = `${kind}:${label.toLowerCase()}`;
      const row = rows.find((other) => other.key === key);
      if (row) {
        if (!row.ids.some((id) => sameRule(id, rule))) row.ids.push(rule);
      } else rows.push({ key, kind, label, ids: [rule] });
    }
  }
  return rows;
}

export function otherPlatformRules(snapshot: Pick<AppRulesSnapshot, "float" | "exclude">, platform: Platform): number {
  return [...snapshot.float, ...snapshot.exclude].filter((rule) => {
    const other = rulePlatform(rule);
    return other !== null && other !== platform;
  }).length;
}

export function rowForApp(rows: RuleRow[], platform: Platform, app: InstalledApp): RuleRow | undefined {
  const matches = rows.filter((row) => row.ids.some((id) => ruleNamesApp(id, platform, app)));
  return matches.find((row) => row.kind === "exclude") ?? matches[0];
}

export function rowForRule(rows: RuleRow[], rule: AppRule): RuleRow | undefined {
  const matches = rows.filter((row) => row.ids.some((id) => sameRule(id, rule)));
  return matches.find((row) => row.kind === "exclude") ?? matches[0];
}

export type RuleFilter = "all" | RuleKind;

export function filterRows(rows: RuleRow[], text: string, filter: RuleFilter): RuleRow[] {
  const query = text.trim().toLowerCase();
  return rows.filter((row) => (filter === "all" || row.kind === filter)
    && (!query || rowName(row).toLowerCase().includes(query) || row.ids.some((id) => ruleIdText(id).toLowerCase().includes(query))));
}

export function pendingFor(row: RuleRow, releases: PendingExclusionRelease[]): PendingExclusionRelease[] {
  return releases.filter((release) => row.ids.some((id) =>
    ruleNamesApp(id, "macos", { name: release.appName, app: { kind: "bundleId", id: release.bundleId } })));
}

export function joinNames(names: string[]): string {
  const unique = [...new Set(names)];
  if (unique.length <= 1) return unique[0] ?? "";
  return `${unique.slice(0, -1).join(", ")} and ${unique[unique.length - 1]}`;
}
