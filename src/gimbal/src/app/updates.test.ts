import { describe, expect, it, vi } from "vitest";
import type { Channel } from "@tauri-apps/api/core";
import {
  checkForUpdate,
  fakeUpdate,
  installUpdate,
  progressLabel,
  progressPercent,
  releaseDay,
  setUpdateChannel,
  updateChannel,
  type InstallProgress,
  type UpdateInfo,
} from "./updates";
import { mockCommands } from "../test/mockCommands";

const INFO: UpdateInfo = { current: "0.3.0", version: "0.4.0", date: null, changes: [{ version: "0.4.0", items: ["Faster"] }] };

/** An install_update fake that reports `steps` on the page's channel. */
function reporting(steps: InstallProgress[]) {
  return ({ onProgress }: { onProgress: Channel<InstallProgress> }) => {
    for (const step of steps) onProgress.onmessage(step);
    return null;
  };
}

describe("fakeUpdate", () => {
  it("returns the update fake_update offers", async () => {
    const calls = mockCommands({ fake_update: () => INFO });
    await expect(fakeUpdate()).resolves.toEqual(INFO);
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update"]);
  });
});

describe("checkForUpdate", () => {
  it("offers the fake update without checking", async () => {
    const calls = mockCommands({ fake_update: () => INFO });
    await expect(checkForUpdate()).resolves.toEqual({ info: INFO, fake: true });
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update"]);
  });

  it("offers the release check_update finds", async () => {
    const calls = mockCommands({ fake_update: () => null, check_update: () => INFO });
    await expect(checkForUpdate()).resolves.toEqual({ info: INFO, fake: false });
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update", "check_update"]);
  });

  it("offers nothing when this copy is up to date", async () => {
    mockCommands({ fake_update: () => null, check_update: () => null });
    await expect(checkForUpdate()).resolves.toBeNull();
  });

  it("rejects with why the check failed", async () => {
    mockCommands({
      fake_update: () => null,
      check_update: () => {
        throw "Could not check for updates: timed out";
      },
    });
    await expect(checkForUpdate()).rejects.toBe("Could not check for updates: timed out");
  });
});

describe("installUpdate", () => {
  it("reports the download, then restarts on a real update", async () => {
    const calls = mockCommands({
      install_update: reporting([{ downloaded: 0, total: null }, { downloaded: 50, total: 100 }]),
      "plugin:process|restart": () => null,
    });
    const progress = vi.fn();
    await installUpdate({ info: INFO, fake: false }, progress);
    expect(progress.mock.calls).toEqual([[{ downloaded: 0, total: null }], [{ downloaded: 50, total: 100 }]]);
    expect(calls.map((call) => call.cmd)).toEqual(["install_update", "plugin:process|restart"]);
  });

  it("never restarts for a fake update", async () => {
    const calls = mockCommands({ install_update: reporting([{ downloaded: 100, total: 100 }]) });
    await installUpdate({ info: INFO, fake: true }, () => {});
    expect(calls.map((call) => call.cmd)).toEqual(["install_update"]);
  });

  it("rejects with why an install failed, without restarting", async () => {
    const calls = mockCommands({
      install_update: () => {
        throw "The update could not be installed: bad signature";
      },
    });
    await expect(installUpdate({ info: INFO, fake: false }, () => {})).rejects.toBe("The update could not be installed: bad signature");
    expect(calls.map((call) => call.cmd)).not.toContain("plugin:process|restart");
  });
});

describe("the update channel", () => {
  it("reads the channel and saves a new one", async () => {
    const calls = mockCommands({ update_channel: () => "edge", set_update_channel: () => null });
    await expect(updateChannel()).resolves.toBe("edge");
    await setUpdateChannel("stable");
    expect(calls).toEqual([
      { cmd: "update_channel", payload: {} },
      { cmd: "set_update_channel", payload: { channel: "stable" } },
    ]);
  });
});

describe("labels", () => {
  it("names the release day, or nothing for a missing or bad date", () => {
    expect(releaseDay("2026-11-12T09:00:00Z")).toMatch(/12/);
    expect(releaseDay(null)).toBeNull();
    expect(releaseDay("soon")).toBeNull();
  });

  it("counts the download in megabytes and percent", () => {
    expect(progressLabel(18_200_000, 28_400_000)).toBe("18.2 of 28.4 MB");
    expect(progressLabel(18_200_000, null)).toBe("18.2 MB");
    expect(progressPercent({ downloaded: 25, total: 100 })).toBe(25);
    expect(progressPercent({ downloaded: 200, total: 100 })).toBe(100);
    expect(progressPercent({ downloaded: 25, total: null })).toBeNull();
  });
});
