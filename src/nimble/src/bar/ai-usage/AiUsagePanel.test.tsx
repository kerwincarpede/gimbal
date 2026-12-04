import { mockWindows } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { AiUsagePanel } from "./AiUsagePanel";
import { AiUsageReadings } from "./AiUsageWidget";
import { limit, provider, usage } from "./fixtures";

beforeEach(() => mockWindows("bar-local"));

function panel() {
  render(
    <AiUsageReadings>
      <AiUsagePanel />
    </AiUsageReadings>,
  );
}

it("lists each provider's limits with balance, reset time and pace line", async () => {
  const calls = mockCommands({
    ai_usage: () => usage({
      providers: [provider({
        detail: "Max",
        limits: [limit({ name: "Weekly", remaining: 64, resetsInMinutes: 130, pace: 50, resetsAt: 1 })],
      })],
    }),
  });
  panel();
  const claude = await screen.findByRole("region", { name: "Claude" });
  expect(within(claude).getByText("Max")).toBeInTheDocument();
  expect(within(claude).getByText("64%")).toBeInTheDocument();
  expect(within(claude).getByText("Resets in 2 h 10 min")).toBeInTheDocument();
  expect(within(claude).getByRole("img", { name: "Weekly: 64% left" })).toBeInTheDocument();
  expect(within(claude).getByTestId("pace")).toHaveStyle({ insetInlineStart: "50%" });
  const lowest = screen.getByRole("region", { name: "Lowest balance" });
  expect(lowest).toHaveTextContent("64%");
  expect(lowest).toHaveTextContent("Claude · Weekly");
  // Opening it reads local state only, and never refreshes.
  const commands = calls.map(({ cmd }) => cmd);
  expect(commands).toContain("ai_usage");
  expect(commands).not.toContain("ai_usage_refresh");
});

it("warns when a limit is behind pace", async () => {
  mockCommands({
    ai_usage: () => usage({
      providers: [provider({
        limits: [limit({ name: "Weekly", remaining: 40, tone: "warn", pace: 58, behind: 18 })],
        warning: { limit: "Weekly", behind: 18, runsOutAt: null },
      })],
    }),
  });
  panel();
  expect(await screen.findByText("Weekly is 18% behind pace.")).toBeInTheDocument();
  expect(screen.getByRole("img", { name: "Weekly: 40% left, 18% behind pace" })).toBeInTheDocument();
  expect(screen.getByText("40%").closest("li")).toHaveAttribute("data-tone", "warn");
});

it("dims a stale provider and shows its age, and says a provider has no reading", async () => {
  mockCommands({
    ai_usage: () => usage({
      summary: { percent: 35, tone: "ok", stale: true, ageMinutes: 33, provider: "Gemini", limit: "Daily", balances: [] },
      providers: [
        provider({ id: "gemini", name: "Gemini", status: "stale", ageMinutes: 33, limits: [limit({ name: "Daily", remaining: 35 })] }),
        provider({ id: "codex", name: "Codex", status: "none", ageMinutes: null, limits: [], message: "Signed out" }),
      ],
    }),
  });
  panel();
  const gemini = await screen.findByRole("region", { name: "Gemini" });
  expect(gemini).toHaveAttribute("data-status", "stale");
  expect(within(gemini).getByText("Checked 33 min ago")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Lowest balance" })).getByText("33 min old")).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Codex" })).toHaveTextContent("No reading. Signed out");
});

it("runs Refresh only when asked, and shows why it could not start", async () => {
  const calls = mockCommands({
    ai_usage: () => usage({ providers: [provider()] }),
    ai_usage_refresh: () => { throw "Could not start the command: no such file"; },
  });
  panel();
  const refresh = await screen.findByRole("button", { name: "Refresh" });
  expect(calls.map(({ cmd }) => cmd)).not.toContain("ai_usage_refresh");
  fireEvent.click(refresh);
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not start the command: no such file");
  expect(calls.filter(({ cmd }) => cmd === "ai_usage_refresh")).toHaveLength(1);
});

it("disables Refresh with a hint that opens the Bar page when no command is set", async () => {
  let fail = false;
  const calls = mockCommands({
    ai_usage: () => usage({ providers: [provider()], refresh: { configured: false, running: false, error: null } }),
    bar_open_page: () => { if (fail) throw "This window has no Workspace bar."; return null; },
  });
  panel();
  expect(await screen.findByRole("button", { name: "Refresh" })).toBeDisabled();
  const note = screen.getByText(/Set a refresh command on the/);
  expect(note).toHaveTextContent("Set a refresh command on the Bar page.");
  fireEvent.click(screen.getByRole("button", { name: "Bar page" }));
  await waitFor(() => expect(calls.map(({ cmd }) => cmd)).toContain("bar_open_page"));
  fail = true;
  fireEvent.click(screen.getByRole("button", { name: "Bar page" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("This window has no Workspace bar.");
  expect(screen.getByText("/Users/me/.config/nimble/widgets/ai-usage.json")).toBeInTheDocument();
});

it("shows a running refresh and says when there is no file", async () => {
  mockCommands({
    ai_usage: () => usage({ providers: [], refresh: { configured: true, running: true, error: null } }),
  });
  panel();
  await waitFor(() => expect(screen.getByRole("button", { name: "Refreshing…" })).toBeDisabled());
  expect(screen.getByText("No AI usage file yet. Your script writes it.")).toBeInTheDocument();
});
