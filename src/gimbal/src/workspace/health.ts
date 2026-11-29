import { useEffect, useState } from "react";
import { hereName } from "../app/platform";
import { runtime } from "../runtime/api";
import { PLATFORM_NAMES, type Action, type AppId, type Platform } from "../runtime/types";
import { workspace } from "./api";

/** How ready an item is to open on this computer. */
export type Health =
  | { kind: "ok"; text: "Ready" }
  | { kind: "missing"; text: string }
  | { kind: "untrusted"; text: "Not trusted yet" }
  | { kind: "off"; text: string };

/** Health from what the backend reported; anything not checked yet is Ready. */
export function healthOf(item: Action, platform: Platform, installed: Map<string, boolean>, trusted: Map<string, boolean>): Health {
  const target = item.targets[platform];
  if (target.type === "unavailable") return { kind: "off", text: `Not set up on ${PLATFORM_NAMES[platform]}` };
  if (target.type === "app" && installed.get(JSON.stringify(target.app)) === false) {
    return { kind: "missing", text: `Not installed on ${hereName(platform)}` };
  }
  if (target.type === "command" && trusted.get(JSON.stringify(target.command)) === false) return { kind: "untrusted", text: "Not trusted yet" };
  return { kind: "ok", text: "Ready" };
}

/** Whether an item needs the user's attention: a missing app or an untrusted command. */
export function needsAttention(health: Health): boolean {
  return health.kind === "missing" || health.kind === "untrusted";
}

/**
 * Asks the backend which apps resolve here and which commands are trusted,
 * for every item in `items`, and keeps the answers by target.
 */
export function useHealthChecks(items: Action[], platform: Platform, refresh = 0) {
  const [installed, setInstalled] = useState(new Map<string, boolean>());
  const [trusted, setTrusted] = useState(new Map<string, boolean>());
  const apps: AppId[] = [];
  const commands = [];
  for (const item of items) {
    const target = item.targets[platform];
    if (target.type === "app") apps.push(target.app);
    if (target.type === "command") commands.push(target.command);
  }
  const appsKey = JSON.stringify(apps);
  const commandsKey = JSON.stringify(commands);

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
  }, [appsKey, refresh]);

  useEffect(() => {
    let current = true;
    const list = JSON.parse(commandsKey) as Parameters<typeof runtime<"isTrusted">>[0]["command"][];
    for (const command of list) {
      runtime({ kind: "isTrusted", command })
        .then((yes) => current && setTrusted((before) => new Map(before).set(JSON.stringify(command), yes)))
        .catch(() => {});
    }
    return () => {
      current = false;
    };
  }, [commandsKey, refresh]);

  return { installed, trusted };
}
