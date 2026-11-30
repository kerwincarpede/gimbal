import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";

/** Which releases this copy updates to. Mirrors `UpdateChannel` in src-tauri/src/update.rs. */
export type UpdateChannel = "stable" | "edge";

/** The channel this copy updates from. */
export function updateChannel(): Promise<UpdateChannel> {
  return invoke<UpdateChannel>("update_channel");
}

/** Saves the channel and forgets the update the old one offered. */
export function setUpdateChannel(channel: UpdateChannel): Promise<void> {
  return invoke<void>("set_update_channel", { channel });
}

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
 * The newer release on the chosen channel, or null when this copy is up to date. Rejects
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

