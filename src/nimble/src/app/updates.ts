import { Channel, invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";

export type UpdateChannel = "stable" | "edge";

export function updateChannel(): Promise<UpdateChannel> {
  return invoke<UpdateChannel>("update_channel");
}

export function setUpdateChannel(channel: UpdateChannel): Promise<void> {
  return invoke<void>("set_update_channel", { channel });
}

export interface UpdateChanges {
  version: string;
  items: string[];
}

export interface UpdateInfo {
  current: string;
  version: string;
  date: string | null;
  changes: UpdateChanges[];
}

export interface InstallProgress {
  downloaded: number;
  total: number | null;
}

export interface AvailableUpdate {
  info: UpdateInfo;
  fake: boolean;
}

export function fakeUpdate(): Promise<UpdateInfo | null> {
  return invoke<UpdateInfo | null>("fake_update");
}

export async function checkForUpdate(): Promise<AvailableUpdate | null> {
  const fake = await fakeUpdate();
  if (fake) return { info: fake, fake: true };
  const info = await invoke<UpdateInfo | null>("check_update");
  return info ? { info, fake: false } : null;
}

export async function installUpdate(update: AvailableUpdate, onProgress: (progress: InstallProgress) => void): Promise<void> {
  const channel = new Channel<InstallProgress>();
  channel.onmessage = onProgress;
  await invoke<void>("install_update", { onProgress: channel });
  if (!update.fake) await relaunch();
}

export function releaseDay(date: string | null): string | null {
  if (!date) return null;
  const parsed = new Date(date);
  if (Number.isNaN(parsed.getTime())) return null;
  return parsed.toLocaleDateString(undefined, { day: "numeric", month: "long" });
}

export function progressLabel(downloaded: number, total: number | null): string {
  const mb = (bytes: number) => (bytes / 1_000_000).toFixed(1);
  return total ? `${mb(downloaded)} of ${mb(total)} MB` : `${mb(downloaded)} MB`;
}

export function progressPercent(progress: InstallProgress): number | null {
  return progress.total ? Math.min(100, (progress.downloaded * 100) / progress.total) : null;
}
