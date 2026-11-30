import { Channel, invoke } from "@tauri-apps/api/core";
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

/** What one version brought. Mirrors `Changes` in src-tauri/src/update.rs. */
export interface UpdateChanges {
  version: string;
  items: string[];
}

/** An update a check found. Mirrors `UpdateInfo` in src-tauri/src/update.rs. */
export interface UpdateInfo {
  /** This copy's version. */
  current: string;
  /** The update's version. */
  version: string;
  /** When the update was published, in RFC 3339, when known. */
  date: string | null;
  /** What each version since this one brought, newest first. */
  changes: UpdateChanges[];
}

/** How far the download has got. Mirrors `InstallProgress` in src-tauri/src/update.rs. */
export interface InstallProgress {
  downloaded: number;
  /** The download's size, when the server says. */
  total: number | null;
}

/** An update this copy can install. */
export interface AvailableUpdate {
  info: UpdateInfo;
  /** A debug build's fake update: installing it only pretends to download, and never restarts. */
  fake: boolean;
}

/**
 * The update `fake_update` in src-tauri/src/update.rs offers, or null.
 * Only a debug build run with GIMBAL_FAKE_UPDATE set returns one.
 */
export function fakeUpdate(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>("fake_update");
}

/**
 * The newer release on the chosen channel, or null when this copy is up to date. Rejects
 * with the reason when the check fails.
 */
export async function checkForUpdate(): Promise<AvailableUpdate | null> {
  const fake = await fakeUpdate();
  if (fake) return { info: fake, fake: true };
  const info = await invoke<UpdateInfo | null>("check_update");
  return info ? { info, fake: false } : null;
}

/**
 * Downloads and installs `update`, reporting the download as it goes, then
 * restarts Gimbal on it. A fake update only reports progress.
 */
export async function installUpdate(update: AvailableUpdate, onProgress: (progress: InstallProgress) => void): Promise<void> {
  const channel = new Channel<InstallProgress>();
  channel.onmessage = onProgress;
  await invoke<void>("install_update", { onProgress: channel });
  if (!update.fake) await relaunch();
}

/** "12 November", or null without a readable date. */
export function releaseDay(date: string | null): string | null {
  if (!date) return null;
  const parsed = new Date(date);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toLocaleDateString(undefined, { day: "numeric", month: "long" });
}

/** "18.2 of 28.4 MB", or "18.2 MB" when the size is not known. */
export function progressLabel(downloaded: number, total: number | null): string {
  const mb = (bytes: number) => (bytes / 1_000_000).toFixed(1);
  return total ? `${mb(downloaded)} of ${mb(total)} MB` : `${mb(downloaded)} MB`;
}

/** How much of the download is done, 0 to 100, or null when the size is not known. */
export function progressPercent(progress: InstallProgress): number | null {
  return progress.total ? Math.min(100, (progress.downloaded * 100) / progress.total) : null;
}
