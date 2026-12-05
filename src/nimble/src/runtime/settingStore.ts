import { listen } from "@tauri-apps/api/event";
import { CONFIG_CHANGED_EVENT, runtime } from "./api";

const KEYS = ["autosave", "keyboard", "highlight", "aiUsage"] as const;
export type SettingKey = (typeof KEYS)[number];

const values = new Map<SettingKey, unknown>();
const listeners = new Set<() => void>();
let started = false;

function notify() {
  for (const listener of listeners) listener();
}

const versions = new Map<SettingKey, number>();
const confirmed = new Map<SettingKey, unknown>();
const writing = new Map<SettingKey, Promise<unknown>>();

function version(key: SettingKey): number {
  return versions.get(key) ?? 0;
}

function put(key: SettingKey, value: unknown) {
  if (value === null || value === undefined) values.delete(key);
  else values.set(key, value);
}

function reload() {
  for (const key of KEYS) {
    const asked = version(key);
    runtime({ kind: "setting", key })
      .then((value) => {
        if (version(key) !== asked || writing.has(key)) return;
        confirmed.set(key, value);
        put(key, value);
        notify();
      })
      .catch(() => {});
  }
}

function start() {
  if (started) return;
  started = true;
  reload();
  listen(CONFIG_CHANGED_EVENT, reload).catch(() => {});
}

export function setting(key: SettingKey): unknown {
  start();
  return values.get(key);
}

export function saveSetting(key: SettingKey, value: unknown): Promise<void> {
  if (!confirmed.has(key)) confirmed.set(key, values.get(key));
  const mine = version(key) + 1;
  versions.set(key, mine);
  put(key, value);
  notify();
  const write = (writing.get(key) ?? Promise.resolve())
    .catch(() => {})
    .then(() => {
      if (version(key) !== mine) return;
      return runtime({ kind: "setSetting", key, value }).then(
        () => {
          confirmed.set(key, value);
        },
        (error: unknown) => {
          if (version(key) === mine) {
            put(key, confirmed.get(key));
            notify();
          }
          throw error;
        },
      );
    });
  writing.set(key, write);
  const done = () => {
    if (writing.get(key) === write) writing.delete(key);
  };
  write.then(done, done);
  return write;
}

export function startSettings() {
  started = false;
  start();
}

export function subscribeSettings(listener: () => void) {
  start();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function resetSettings(initial: Partial<Record<SettingKey, unknown>> = {}) {
  values.clear();
  confirmed.clear();
  versions.clear();
  writing.clear();
  for (const [key, value] of Object.entries(initial)) values.set(key as SettingKey, value);
  started = true;
  notify();
}
