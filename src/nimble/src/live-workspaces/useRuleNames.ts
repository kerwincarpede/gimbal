import { useEffect, useMemo, useState } from "react";
import type { Platform } from "../runtime/types";
import { workspace, type AppRulesSnapshot, type InstalledApp } from "../workspace/api";
import { bundleIdForName, catalogBundleName, ruleRows } from "./ruleModel";

// Matches the workspace API's per-request limit.
const BATCH_SIZE = 1000;

/** Shares in-flight lookups and remembers misses while this panel is open. */
function createBundleLookup() {
  const cache = new Map<string, Promise<string | null>>();
  return async (ids: string[]) => {
    const missing = [...new Set(ids.filter((id) => !cache.has(id)))];
    for (let offset = 0; offset < missing.length; offset += BATCH_SIZE) {
      const bundleIds = missing.slice(offset, offset + BATCH_SIZE);
      const batch = workspace({ kind: "bundleNames", bundleIds }).catch(() => []);
      bundleIds.forEach((id, index) => cache.set(id, batch.then((names) => names[index] ?? null)));
    }
    const names = new Map<string, string>();
    await Promise.all(ids.map(async (id) => {
      const name = await cache.get(id);
      if (name) names.set(id, name);
    }));
    return names;
  };
}

/** Resolves names for App rules independently of the picker search. */
export function useRuleNames(rules: AppRulesSnapshot | null, platform: Platform, apps: InstalledApp[] | null) {
  const [lookup] = useState(createBundleLookup);
  const [names, setNames] = useState(() => new Map<string, string>());
  const rows = useMemo(() => rules ? ruleRows(rules, platform, apps) : [], [rules, platform, apps]);
  // Form groups before resolving names so a shared label stays together.
  const candidates = useMemo(() => rows.map((row) =>
    row.ids.length === 1 ? bundleIdForName(row.ids[0], platform) : undefined), [rows, platform]);
  useEffect(() => {
    if (!apps) return;
    const missing = candidates.filter((id): id is string => !!id && !catalogBundleName(id, apps));
    if (!missing.length) return;
    let current = true;
    void lookup(missing).then((resolved) => {
      if (current) setNames(resolved);
    });
    return () => {
      current = false;
    };
  }, [apps, candidates, lookup]);
  return {
    lookup,
    rows: rows.map((row, index) => {
      const id = candidates[index];
      const displayName = id && apps ? catalogBundleName(id, apps) ?? names.get(id) : undefined;
      return displayName ? { ...row, displayName } : row;
    }),
  };
}
