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
        case "setOverride":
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
  it("saves autosave as a shared setting and the keyboard as this computer's own", async () => {
    const calls = backend({});
    await saveSetting("autosave", false);
    await saveSetting("keyboard", "iso", true);
    expect(requests(calls)).toEqual([
      { kind: "setSetting", key: "autosave", value: false },
      { kind: "setOverride", key: "keyboard", value: "iso" },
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
    await expect(saveSetting("keyboard", "iso", true)).rejects.toThrow("settings.toml has a mistake");
    expect(setting("keyboard")).toBeUndefined();
  });
});
