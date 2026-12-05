import { useEffect, useState } from "react";
import { hereName } from "../app/platform";
import { PLATFORM_NAMES, type Action, type AppId, type Platform } from "../runtime/types";
import { workspace } from "./api";

export type Health =
  | { kind: "ok"; text: "Ready" }
  | { kind: "missing"; text: string }
  | { kind: "off"; text: string };

export function healthOf(item: Action, platform: Platform, installed: Map<string, boolean>): Health {
  const target = item.targets[platform];
  if (target.type === "unavailable") return { kind: "off", text: `Not set up on ${PLATFORM_NAMES[platform]}` };
  if (target.type === "app" && installed.get(JSON.stringify(target.app)) === false) {
    return { kind: "missing", text: `Not installed on ${hereName(platform)}` };
  }
  return { kind: "ok", text: "Ready" };
}

export function needsAttention(health: Health): boolean {
  return health.kind === "missing";
}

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
