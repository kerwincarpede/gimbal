import { listen } from "@tauri-apps/api/event";
import { CONFIG_CHANGED_EVENT, runtime } from "./api";

/**
 * Nimble's own settings the page keeps, read from settings.toml or this
 * computer's override in computers.toml and kept in step with outside edits.
 * A shared setting saves where this computer reads it from; a per-computer
 * one (such as the keyboard) always saves as this computer's override.
 */
const KEYS = ["autosave", "keyboard", "highlight"] as const;
export type SettingKey = (typeof KEYS)[number];

const values = new Map<SettingKey, unknown>();
const listeners = new Set<() => void>();
let started = false;

function notify() {
  for (const listener of listeners) listener();
}

/** Bumped by every save, so a read that started before one doesn't undo it. */
const versions = new Map<SettingKey, number>();
/** The value last read from or written to the backend, to fall back to when a save fails. */
const confirmed = new Map<SettingKey, unknown>();
/** Each key's latest write, so writes go one at a time and in order. */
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
        // A save since this read began is newer than what it found: a slider
        // being dragged writes many times, and each write announces a change.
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

/** The setting as last read; undefined until read or when unset. */
export function setting(key: SettingKey): unknown {
  start();
  return values.get(key);
}

/**
 * Saves a setting; `perComputer` keeps it as this computer's own. The page
 * shows the new value at once and goes back to the old one if the save
 * fails, such as when settings.toml has a mistake, rejecting with why.
 */
export function saveSetting(key: SettingKey, value: unknown, perComputer = false): Promise<void> {
  if (!confirmed.has(key)) confirmed.set(key, values.get(key));
  const mine = version(key) + 1;
  versions.set(key, mine);
  put(key, value);
  notify();
  // Writes go one at a time, and one a newer save replaces is skipped, so
  // dragging a slider sends its latest value rather than every step.
  const write = (writing.get(key) ?? Promise.resolve())
    .catch(() => {})
    .then(() => {
      if (version(key) !== mine) return;
      return runtime(perComputer ? { kind: "setOverride", key, value } : { kind: "setSetting", key, value }).then(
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

/** For tests: reads every setting from the backend again, as a change does. */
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

/** For tests: starts from `initial` without reading the backend. */
export function resetSettings(initial: Partial<Record<SettingKey, unknown>> = {}) {
  values.clear();
  confirmed.clear();
  versions.clear();
  writing.clear();
  for (const [key, value] of Object.entries(initial)) values.set(key as SettingKey, value);
  started = true;
  notify();
}
