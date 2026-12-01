import { emit } from "@tauri-apps/api/event";
import { afterEach, describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { THEME_EVENT, followTheme, showTheme } from "./theme";
import { waitFor } from "@testing-library/react";

afterEach(() => showTheme("system"));

describe("theme", () => {
  it("forces Light or Dark and leaves Auto to the computer", () => {
    const root = document.createElement("html");
    showTheme("dark", root);
    expect(root.dataset.theme).toBe("dark");
    showTheme("light", root);
    expect(root.dataset.theme).toBe("light");
    showTheme("system", root);
    expect(root.dataset.theme).toBeUndefined();
  });

  it("shows the saved theme and follows changes from other windows until stopped", async () => {
    mockCommands({ theme: () => "dark", "plugin:event|listen": () => 1, "plugin:event|unlisten": () => null });
    const stop = followTheme();
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("dark"));
    await emit(THEME_EVENT, "light");
    await waitFor(() => expect(document.documentElement.dataset.theme).toBe("light"));
    stop();
  });

  it("keeps the computer's theme when the saved one cannot be read", async () => {
    mockCommands({});
    const stop = followTheme();
    await Promise.resolve();
    expect(document.documentElement.dataset.theme).toBeUndefined();
    stop();
  });
});
