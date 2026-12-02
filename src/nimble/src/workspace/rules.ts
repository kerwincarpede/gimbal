import type { Action, AppId, Platform } from "../runtime/types";
import type { AppRule } from "./api";

/** Matches `EXCLUDED_PLACEMENT` in src-tauri/src/workspace/layout/mod.rs. */
export const EXCLUDED_LABEL = "Excluded · not positioned";

function nonEmpty(value?: string | null): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

function stripDesktop(value: string): string {
  const trimmed = value.trim();
  return trimmed.endsWith(".desktop") ? trimmed.slice(0, -".desktop".length) : trimmed;
}

function sameWindowsExe(rule: string, target: string): boolean {
  const normalizedRule = rule.trim().replace(/\//g, "\\");
  const normalizedTarget = target.trim().replace(/\//g, "\\");
  if (!normalizedRule || !normalizedTarget) return false;
  if (normalizedRule.includes("\\")) {
    return normalizedRule.toLowerCase() === normalizedTarget.toLowerCase();
  }
  const targetName = normalizedTarget.split("\\").pop() ?? normalizedTarget;
  return (
    normalizedRule.toLowerCase() === normalizedTarget.toLowerCase() ||
    normalizedRule.toLowerCase() === targetName.toLowerCase()
  );
}

/** The single platform an app rule applies to, mirroring `AppRule::effective_platform` in Rust. */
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

/** Whether `rule` matches `app` on `platform` by exact platform-qualified identity. */
export function ruleMatchesApp(
  rule: AppRule,
  platform: Platform,
  app: AppId,
  appName?: string,
  wmClass?: string,
): boolean {
  if (rulePlatform(rule) !== platform) return false;
  switch (platform) {
    case "macos": {
      if (app.kind !== "bundleId") return false;
      const bundle = nonEmpty(rule.bundleId);
      const name = nonEmpty(rule.appName);
      const candidateName = nonEmpty(appName);
      return (
        (bundle !== null && app.id === bundle) ||
        (name !== null && candidateName !== null && name.toLowerCase() === candidateName.toLowerCase())
      );
    }
    case "windows": {
      const exe = nonEmpty(rule.exe);
      const aumid = nonEmpty(rule.aumid);
      if (app.kind === "exe") return exe !== null && sameWindowsExe(exe, app.path);
      if (app.kind === "aumid") return aumid !== null && app.id.trim() === aumid;
      return false;
    }
    case "linux": {
      if (app.kind !== "desktopId") return false;
      const desktopId = nonEmpty(rule.desktopId);
      const cls = nonEmpty(rule.wmClass);
      const candidateClass = nonEmpty(wmClass);
      return (
        (desktopId !== null && stripDesktop(app.id) === stripDesktop(desktopId)) ||
        (cls !== null && candidateClass !== null && candidateClass === cls)
      );
    }
  }
}

/** Whether any rule in `rules` excludes `app` on `platform`. */
export function isExcludedApp(
  rules: AppRule[],
  platform: Platform,
  app: AppId,
  appName?: string,
  wmClass?: string,
): boolean {
  return rules.some((rule) => ruleMatchesApp(rule, platform, app, appName, wmClass));
}

/** Whether a Bench item targets an excluded app on `platform`. */
export function isExcludedItem(rules: AppRule[], platform: Platform, item: Action): boolean {
  const target = item.targets[platform];
  if (target.type !== "app") return false;
  return isExcludedApp(rules, platform, target.app, item.label);
}
