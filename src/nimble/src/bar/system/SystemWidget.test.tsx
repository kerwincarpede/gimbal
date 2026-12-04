import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { systemReadingEvent, type SystemReading } from "./api";
import { SystemReadings, SystemWidget } from "./SystemWidget";

function reading(revision: number, cpuPercent: number | null, memoryPercent: number | null): SystemReading {
  return {
    revision,
    cpuPercent,
    cpuHistory: [],
    detail: null,
    memory: memoryPercent === null ? null : { usedBytes: memoryPercent, totalBytes: 100, usedPercent: memoryPercent },
  };
}

function expectReading(label: string, glyphs: string) {
  const value = glyphs.trimStart();
  const description = value === "—" ? `${label} unavailable` : `${label}: ${value}`;
  const widget = screen.getByRole("button", { name: description });
  expect(widget).toHaveAttribute("title", description);
  const display = widget.querySelector(".bar-system-value");
  expect(display).toHaveAttribute("aria-hidden", "true");

  // jsdom doesn't paint the clips; check which real glyph occupies each clip's first row.
  const strips = display?.querySelectorAll<HTMLElement>(".bar-system-glyph-strip") ?? [];
  const selected = Array.from(strips, (strip) => {
    const offset = /^translate3d\(0, (-?\d+)em, 0\)$/.exec(strip.style.transform);
    expect(offset).not.toBeNull();
    return strip.children[-Number(offset?.[1])]?.textContent;
  });
  expect(selected).toEqual([...glyphs]);
  return widget;
}

it("shows exact CPU and memory updates without rewriting the glyphs", async () => {
  mockWindows("bar-local");
  mockCommands({ system_reading: () => reading(1, 0, 7) });
  render(
    <SystemReadings>
      <SystemWidget kind="cpu" iconOnly={false} expanded={false} onClick={() => {}} />
      <SystemWidget kind="memory" iconOnly={false} expanded={false} onClick={() => {}} />
    </SystemReadings>,
  );
  await screen.findByRole("button", { name: "CPU: 0%" });
  const cpu = expectReading("CPU", "  0%");
  const memory = expectReading("Memory", "  7%");

  const onGlyphMutation = vi.fn();
  const observer = new MutationObserver(onGlyphMutation);
  for (const widget of [cpu, memory]) {
    observer.observe(widget, { subtree: true, characterData: true, childList: true });
  }
  try {
    const updates = [
      [7, "  7%", 42, " 42%"],
      [42, " 42%", 100, "100%"],
      [100, "100%", null, "   —"],
      [null, "   —", 0, "  0%"],
      [0, "  0%", 7, "  7%"],
    ] as const;
    for (const [index, [cpuPercent, cpuGlyphs, memoryPercent, memoryGlyphs]] of updates.entries()) {
      await act(() => emit(systemReadingEvent("bar-local"), reading(index + 2, cpuPercent, memoryPercent)));
      expect(expectReading("CPU", cpuGlyphs)).toBe(cpu);
      expect(expectReading("Memory", memoryGlyphs)).toBe(memory);
    }
    expect(onGlyphMutation).not.toHaveBeenCalled();
    expect(observer.takeRecords()).toHaveLength(0);
  } finally {
    observer.disconnect();
  }
});
