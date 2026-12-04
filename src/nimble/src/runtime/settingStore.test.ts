import { emit } from "@tauri-apps/api/event";
import { waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { mockCommands, type CommandCall } from "../test/mockCommands";
import type { RuntimeRequest } from "./api";
import { CONFIG_CHANGED_EVENT } from "./api";
import { saveSetting, setting, startSettings } from "./settingStore";

function requests(calls: CommandCall[]): RuntimeRequest[] {
  return calls.map((call) => (call.payload as { request?: RuntimeRequest } | undefined)?.request).filter((r): r is RuntimeRequest => !!r);
}

function backend(stored: Record<string, unknown>, fails = false): CommandCall[] {
  return mockCommands({
    runtime_request: ({ request }) => {
      switch (request.kind) {
        case "setting":
          return stored[request.key] ?? null;
        case "setSetting":
          if (fails) throw new Error("settings.toml has a mistake");
          stored[request.key] = request.value;
          return { revision: "r2" };
        default:
          throw new Error(`Unexpected ${request.kind}`);
      }
    },
  });
}

describe("settingStore", () => {
  it("saves every setting to settings.toml", async () => {
    const calls = backend({});
    await saveSetting("autosave", false);
    await saveSetting("keyboard", "iso");
    expect(requests(calls)).toEqual([
      { kind: "setSetting", key: "autosave", value: false },
      { kind: "setSetting", key: "keyboard", value: "iso" },
    ]);
  });

  it("reads the settings, and reads them again when the configuration changes", async () => {
    const stored: Record<string, unknown> = { autosave: false };
    const calls = backend(stored);
    startSettings();
    await waitFor(() => expect(setting("autosave")).toBe(false));
    stored.autosave = true;
    stored.keyboard = "macbook";
    await emit(CONFIG_CHANGED_EVENT, { revision: "r3", file: "settings" });
    await waitFor(() => expect(setting("keyboard")).toBe("macbook"));
    expect(setting("autosave")).toBe(true);
    expect(requests(calls).filter((r) => r.kind === "setting").length).toBeGreaterThanOrEqual(4);
  });

  it("goes back to the old value and says why when a save fails", async () => {
    backend({}, true);
    await expect(saveSetting("keyboard", "iso")).rejects.toThrow("settings.toml has a mistake");
    expect(setting("keyboard")).toBeUndefined();
  });

  it("sends only the latest of quick saves, one at a time, and keeps them when a read lands late", async () => {
    const stored: Record<string, unknown> = {};
    const finish: Array<() => void> = [];
    const calls = mockCommands({
      runtime_request: ({ request }) => {
        if (request.kind === "setting") return stored[request.key] ?? null;
        if (request.kind !== "setSetting") throw new Error(`Unexpected ${request.kind}`);
        return new Promise((resolve) => {
          finish.push(() => {
            stored[request.key] = request.value;
            resolve({ revision: "r2" });
          });
        });
      },
    });
    // One read per setting the page keeps, and as many again after a change.
    const keys = 4;
    startSettings();
    await waitFor(() => expect(requests(calls).filter((r) => r.kind === "setting")).toHaveLength(keys));
    const first = saveSetting("highlight", { width: 1 });
    await waitFor(() => expect(finish).toHaveLength(1));
    const saves = [first, ...[2, 3, 4].map((width) => saveSetting("highlight", { width }))];
    expect(setting("highlight")).toEqual({ width: 4 });
    // The configuration changes while a save is still on its way, and the read finds the old value.
    await emit(CONFIG_CHANGED_EVENT, { revision: "r1", file: "settings" });
    await waitFor(() => expect(requests(calls).filter((r) => r.kind === "setting")).toHaveLength(2 * keys));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(setting("highlight")).toEqual({ width: 4 });
    finish.shift()?.();
    await waitFor(() => expect(finish).toHaveLength(1));
    expect(setting("highlight")).toEqual({ width: 4 });
    finish.shift()?.();
    await Promise.all(saves);
    expect(requests(calls).filter((r) => r.kind === "setSetting")).toEqual([
      { kind: "setSetting", key: "highlight", value: { width: 1 } },
      { kind: "setSetting", key: "highlight", value: { width: 4 } },
    ]);
    expect(setting("highlight")).toEqual({ width: 4 });
  });
});
