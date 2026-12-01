import { listen } from "@tauri-apps/api/event";
import { CONFIG_CHANGED_EVENT, runtime } from "./api";

/**
 * Nimble's own settings the page keeps, read from settings.toml or this
 * computer's override in computers.toml and kept in step with outside edits.
 * A shared setting saves where this computer reads it from; a per-computer
 * one (such as the keyboard) always saves as this computer's override.
 */
const KEYS = ["autosave", "keyboard"] as const;
export type SettingKey = (typeof KEYS)[number];

const values = new Map<SettingKey, unknown>();
const listeners = new Set<() => void>();
let started = false;

function notify() {
  for (const listener of listeners) listener();
}

function reload() {
  for (const key of KEYS) {
    runtime({ kind: "setting", key })
      .then((value) => {
        if (value === null) values.delete(key);
        else values.set(key, value);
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

/** The setting as last read; undefined until read or when unset. */
export function setting(key: SettingKey): unknown {
  start();
  return values.get(key);
}

/** Saves a setting; `perComputer` keeps it as this computer's own. */
export function saveSetting(key: SettingKey, value: unknown, perComputer = false) {
  values.set(key, value);
  notify();
  runtime(perComputer ? { kind: "setOverride", key, value } : { kind: "setSetting", key, value }).catch(() => {});
}

export function subscribeSettings(listener: () => void) {
  start();
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** For tests: starts from `initial` without reading the backend. */
export function resetSettings(initial: Partial<Record<SettingKey, unknown>> = {}) {
  values.clear();
  for (const [key, value] of Object.entries(initial)) values.set(key as SettingKey, value);
  started = true;
  notify();
}
