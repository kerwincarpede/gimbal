import { useEffect, useState } from "react";
import type { Action, AppId, Platform } from "../runtime/types";
import { workspace } from "./api";
import { useWorkspaces } from "./useWorkspaces";

/** Matches `EXCLUDED_PLACEMENT` in src-tauri/src/workspace/layout/mod.rs. */
export const EXCLUDED_LABEL = "Excluded · not positioned";

/** The apps App rules exclude on this computer, by `appKey`. */
export type ExcludedApps = ReadonlySet<string>;

const NONE: ExcludedApps = new Set();

/** A stable key for an app ID, whatever order its fields arrive in. */
export function appKey(app: AppId): string {
  return `${app.kind}:${app.kind === "exe" ? app.path : app.id}`;
}

/** The app ID an `appKey` came from. */
function keyApp(key: string): AppId {
  const split = key.indexOf(":");
  const kind = key.slice(0, split) as AppId["kind"];
  const value = key.slice(split + 1);
  return kind === "exe" ? { kind, path: value } : { kind, id: value };
}

/** The app a Bench item opens on `platform`, if it opens one. */
function itemApp(platform: Platform, item: Action): AppId | null {
  const target = item.targets[platform];
  return target.type === "app" ? target.app : null;
}

/** Whether a Bench item opens an app that App rules exclude here. */
export function isExcludedItem(excluded: ExcludedApps, platform: Platform, item: Action): boolean {
  const app = itemApp(platform, item);
  return !!app && excluded.has(appKey(app));
}

/**
 * Asks Nimble which of these items' apps are excluded on this computer. The
 * backend matches the app's real identity, as a Bench run does, never the
 * item's label. Rechecks when the configuration changes.
 */
export function useExcludedApps(platform: Platform, items: Action[]): ExcludedApps {
  const revision = useWorkspaces().snapshot?.revision;
  const keys = [...new Set(items.flatMap((item) => {
    const app = itemApp(platform, item);
    return app ? [appKey(app)] : [];
  }))].sort().join("\n");
  const [excluded, setExcluded] = useState<{ keys: string; set: ExcludedApps }>({ keys: "", set: NONE });
  useEffect(() => {
    if (!keys) return;
    let current = true;
    const asked = keys.split("\n");
    workspace({ kind: "excludedApps", apps: asked.map(keyApp) })
      .then((flags) => {
        if (current) setExcluded({ keys, set: new Set(asked.filter((_, index) => flags?.[index])) });
      })
      .catch(() => {
        if (current) setExcluded({ keys, set: NONE });
      });
    return () => { current = false; };
  }, [keys, revision]);
  return keys && excluded.keys === keys ? excluded.set : NONE;
}
