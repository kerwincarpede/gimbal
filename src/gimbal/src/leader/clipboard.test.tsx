import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { clipboardCommand, typingAt, useKeyClipboard } from "./clipboard";
import type { MenuItem } from "./types";

const desk: MenuItem = { type: "workspace", key: "d", label: "Desk", profileId: "desk", mode: "activate" };
const press = (key: string, mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {}) => ({ key, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods });

describe("clipboardCommand", () => {
  it("reads ⌘ on macOS and Ctrl elsewhere", () => {
    expect(clipboardCommand(press("c", { metaKey: true }), true)).toBe("copy");
    expect(clipboardCommand(press("X", { metaKey: true }), true)).toBe("cut");
    expect(clipboardCommand(press("v", { ctrlKey: true }), false)).toBe("paste");
    expect(clipboardCommand(press("c", { ctrlKey: true }), true)).toBeNull();
    expect(clipboardCommand(press("c", { metaKey: true }), false)).toBeNull();
  });

  it("leaves other keys and chords alone", () => {
    expect(clipboardCommand(press("c"), true)).toBeNull();
    expect(clipboardCommand(press("a", { metaKey: true }), true)).toBeNull();
    expect(clipboardCommand(press("c", { metaKey: true, shiftKey: true }), true)).toBeNull();
    expect(clipboardCommand(press("v", { ctrlKey: true, altKey: true }), false)).toBeNull();
  });
});

describe("typingAt", () => {
  it("knows fields and dialogues from the map", () => {
    const input = document.createElement("input");
    const dialog = document.createElement("div");
    dialog.className = "dlg";
    const inside = document.createElement("button");
    dialog.append(inside);
    expect(typingAt(input)).toBe(true);
    expect(typingAt(inside)).toBe(true);
    expect(typingAt(document.createElement("button"))).toBe(false);
    expect(typingAt(null)).toBe(false);
  });
});

describe("useKeyClipboard", () => {
  it("keeps the copied key for the next page that asks", () => {
    const first = renderHook(() => useKeyClipboard());
    act(() => first.result.current[1](desk));
    expect(first.result.current[0]).toBe(desk);
    first.unmount();
    const second = renderHook(() => useKeyClipboard());
    expect(second.result.current[0]).toBe(desk);
    act(() => second.result.current[1](null));
    expect(second.result.current[0]).toBeNull();
  });
});
