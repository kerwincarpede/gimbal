import { useEffect, useState } from "react";
import { hereName } from "../app/platform";
import { PLATFORM_NAMES, type Action, type AppId, type Platform } from "../runtime/types";
import { workspace } from "./api";

/** How ready an item is to open on this computer. */
export type Health =
  | { kind: "ok"; text: "Ready" }
  | { kind: "missing"; text: string }
  | { kind: "off"; text: string };

/** Health from what the backend reported; anything not checked yet is Ready. */
export function healthOf(item: Action, platform: Platform, installed: Map<string, boolean>): Health {
  const target = item.targets[platform];
  if (target.type === "unavailable") return { kind: "off", text: `Not set up on ${PLATFORM_NAMES[platform]}` };
  if (target.type === "app" && installed.get(JSON.stringify(target.app)) === false) {
    return { kind: "missing", text: `Not installed on ${hereName(platform)}` };
  }
  return { kind: "ok", text: "Ready" };
}

/** Whether an item needs the user's attention: a missing app. */
export function needsAttention(health: Health): boolean {
  return health.kind === "missing";
}

/**
 * Asks the backend which apps resolve here, for every item in `items`, and
 * keeps the answers by app.
 */
export function useHealthChecks(items: Action[], platform: Platform) {
  const [installed, setInstalled] = useState(new Map<string, boolean>());
  const apps: AppId[] = [];
  for (const item of items) {
    const target = item.targets[platform];
    if (target.type === "app") apps.push(target.app);
  }
  const appsKey = JSON.stringify(apps);

  useEffect(() => {
    let current = true;
    const list = JSON.parse(appsKey) as AppId[];
    if (!list.length) return;
    workspace({ kind: "checkApps", apps: list })
      .then((found) => {
        if (!current) return;
        setInstalled((before) => {
          const next = new Map(before);
          list.forEach((app, index) => next.set(JSON.stringify(app), found[index] !== false));
          return next;
        });
      })
      .catch(() => {});
    return () => {
      current = false;
    };
  }, [appsKey]);

  return { installed };
}
