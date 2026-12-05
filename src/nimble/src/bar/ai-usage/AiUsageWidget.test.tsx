import { emit } from "@tauri-apps/api/event";
import { mockWindows } from "@tauri-apps/api/mocks";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { applyCss } from "../../test/css";
import { mockCommands } from "../../test/mockCommands";
import { aiUsageEvent } from "./api";
import { AiUsageReadings, AiUsageWidget } from "./AiUsageWidget";
import { noSummary, usage } from "./fixtures";

beforeEach(() => mockWindows("bar-local"));

function ring(onClick = () => {}) {
  render(
    <AiUsageReadings>
      <AiUsageWidget expanded={false} onClick={onClick} />
    </AiUsageReadings>,
  );
}

it("shows the lowest balance as a ring and a percentage", async () => {
  const calls = mockCommands({ ai_usage: () => usage() });
  const onClick = vi.fn();
  ring(onClick);
  const button = await screen.findByRole("button", { name: "AI usage: 64% left (Claude Weekly)" });
  expect(button).toHaveTextContent("64%");
  expect(button).toHaveAttribute("data-state", "live");
  expect(button).toHaveAttribute("data-tone", "ok");
  expect(button.querySelector(".bar-ai-arc")).not.toBeNull();
  fireEvent.click(button);
  expect(onClick).toHaveBeenCalledTimes(1);
  // Mounting only reads the state Rust already has.
  expect(calls.map(({ cmd }) => cmd)).not.toContain("ai_usage_refresh");
});

it("turns amber below 30% or behind pace and red below 10%, as Rust says", async () => {
  mockCommands({ ai_usage: () => usage() });
  ring();
  const button = await screen.findByRole("button", { name: /^AI usage: 64%/ });
  await act(() => emit(aiUsageEvent("bar-local"), usage({ revision: 2, summary: { ...usage().summary, percent: 64, tone: "warn" } })));
  expect(button).toHaveAttribute("data-tone", "warn");
  await act(() => emit(aiUsageEvent("bar-local"), usage({ revision: 3, summary: { ...usage().summary, percent: 8, tone: "bad" } })));
  expect(button).toHaveAttribute("data-tone", "bad");
  expect(button).toHaveTextContent("8%");
});

it("dims a stale ring and gives its age only to screen readers", async () => {
  mockCommands({ ai_usage: () => usage({ summary: { ...usage().summary, stale: true, ageMinutes: 33 } }) });
  ring();
  const button = await screen.findByRole("button", { name: "AI usage: 64% left (Claude Weekly), 33 min old" });
  expect(button).toHaveAttribute("data-state", "stale");
  expect(button).not.toHaveTextContent("33 min");
});

it("says there is no reading", async () => {
  mockCommands({ ai_usage: () => usage({ summary: noSummary }) });
  ring();
  const button = await screen.findByRole("button", { name: "AI usage: no reading" });
  expect(button).toHaveTextContent("AI —");
  expect(button).toHaveAttribute("data-state", "none");
});

it("ignores an older push", async () => {
  mockCommands({ ai_usage: () => usage({ revision: 5 }) });
  ring();
  await screen.findByRole("button", { name: /64%/ });
  await act(() => emit(aiUsageEvent("bar-local"), usage({ revision: 4, summary: { ...usage().summary, percent: 12 } })));
  expect(screen.getByRole("button", { name: /64%/ })).toBeInTheDocument();
});

const balances = [
  { id: "claude", name: "Claude", percent: 64, tone: "ok", stale: false, ageMinutes: null, limit: "Weekly" },
  { id: "codex", name: "Codex", percent: null, tone: "ok", stale: false, ageMinutes: null, limit: null },
  { id: "gemini", name: "Gemini", percent: 35, tone: "warn", stale: true, ageMinutes: 33, limit: "Daily" },
  { id: "zed-ai", name: "zed", percent: 8, tone: "bad", stale: false, ageMinutes: null, limit: "Monthly" },
] as const;

it("shows each provider's mark and lowest balance in provider-id order By provider", async () => {
  const onClick = vi.fn();
  mockCommands({ ai_usage: () => usage({ display: "byProvider", summary: { ...usage().summary, balances: [...balances] } }) });
  ring(onClick);
  const button = await screen.findByRole("button", {
    name: "AI usage: Claude: 64% left (Weekly); Codex: no reading; Gemini: 35% left (Daily), 33 min old; zed: 8% left (Monthly)",
  });
  // Hover opens the panel, so no tooltip covers it.
  expect(button).not.toHaveAttribute("title");
  const items = Array.from(button.querySelectorAll<HTMLElement>(".bar-ai-provider-balance"));
  expect(items.map((item) => item.dataset.provider)).toEqual(["claude", "codex", "gemini", "zed-ai"]);
  expect(items.map((item) => item.querySelector(".bar-ai-value")?.textContent)).toEqual(["64%", "—", "35%", "8%"]);
  expect(items.map((item) => item.dataset.state)).toEqual(["live", "none", "stale", "live"]);
  expect(items[2]).not.toHaveTextContent("33 min");
  expect(items[0].querySelector("svg.bar-ai-mark")).not.toBeNull();
  // An unknown provider gets a monogram.
  expect(items[3].querySelector(".bar-ai-monogram")).toHaveTextContent("Z");
  expect(button.querySelector(".bar-ai-ring")).toBeNull();
  fireEvent.click(button);
  expect(onClick).toHaveBeenCalledTimes(1);
});

it("keeps the lowest balance ring By provider until a provider is listed, and by default", async () => {
  mockCommands({ ai_usage: () => usage({ display: "byProvider" }) });
  ring();
  expect(await screen.findByRole("button", { name: "AI usage: 64% left (Claude Weekly)" })).toBeInTheDocument();
  await act(() => emit(aiUsageEvent("bar-local"), usage({ revision: 2, summary: { ...usage().summary, balances: [...balances] } })));
  expect(screen.getByRole("button", { name: "AI usage: 64% left (Claude Weekly)" }).querySelector(".bar-ai-ring")).not.toBeNull();
});

it("lets By provider grow to fit its providers on a rail", async () => {
  const removeCss = applyCss("src/bar/bar.css", "src/bar/ai-usage/ai-usage.css");
  try {
    mockCommands({ ai_usage: () => usage({ display: "byProvider", summary: { ...usage().summary, balances: [...balances] } }) });
    render(
      <main className="workspace-bar bar-rail bar-rail-left">
        <AiUsageReadings>
          <AiUsageWidget expanded={false} onClick={() => {}} />
        </AiUsageReadings>
      </main>,
    );
    const button = await screen.findByRole("button", { name: /^AI usage: Claude/ });
    const shape = getComputedStyle(button);
    // A fixed height would let three stacked providers draw over the next control.
    expect(shape.height).toBe("auto");
    expect(shape.flexDirection).toBe("column");
    expect(button.querySelectorAll(".bar-ai-provider-balance")).toHaveLength(4);
    expect(getComputedStyle(button.querySelector(".bar-ai-provider-balance") as Element).flexDirection).toBe("column");
  } finally {
    removeCss();
  }
});
