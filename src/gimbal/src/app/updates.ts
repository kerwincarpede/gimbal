import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";

/** An update this copy can install. */
export interface AvailableUpdate {
  version: string;
  /** Downloads and installs the update, then restarts Gimbal on it. */
  install: () => Promise<void>;
}

/**
 * The version `fake_update` in src-tauri/src/update.rs offers, or null.
 * Only a debug build run with GIMBAL_FAKE_UPDATE set returns one.
 */
export function fakeUpdate(): Promise<string | null> {
  return invoke<string | null>("fake_update");
}

/**
 * The newer Stable release, or null when this copy is up to date. Rejects
 * with the reason when the check fails.
 */
export async function checkForUpdate(): Promise<AvailableUpdate | null> {
  const fake = await fakeUpdate();
  if (fake) {
    // Nothing to download: installing a fake update just closes the prompt.
    return { version: fake, install: async () => {} };
  }
  const version = await invoke<string | null>("check_update");
  if (!version) return null;
  return {
    version,
    install: async () => {
      await invoke<void>("install_update");
      await relaunch();
    },
  };
}

/**
 * The startup check: like `checkForUpdate`, but a failed check, such as a
 * 404 before the first Stable release, is null.
 */
export async function findUpdate(): Promise<AvailableUpdate | null> {
  try {
    return await checkForUpdate();
  } catch {
    return null;
  }
}
