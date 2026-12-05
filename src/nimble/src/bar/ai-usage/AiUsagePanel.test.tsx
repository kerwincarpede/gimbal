import { mockWindows } from "@tauri-apps/api/mocks";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { PanelHost } from "../panels/PanelHost";
import { AiUsageReadings } from "./AiUsageWidget";
import { limit, provider, usage } from "./fixtures";

beforeEach(() => mockWindows("bar-local"));

function panel() {
  render(
    <AiUsageReadings>
      <PanelHost panel={{ id: "aiUsage", session: 1, width: 380, height: 520, inset: 24, lastStart: 900, overview: null }}
        displayId="local" layout="full" trigger={null} onSwitch={() => {}} />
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
  const dialog = screen.getByRole("dialog", { name: "AI usage" });
  expect(within(dialog).getByRole("heading", { name: "AI usage" }).parentElement).toHaveTextContent(/^AI usage$/);
  expect(within(claude).getByText("Max")).toBeInTheDocument();
  expect(within(claude).getByText("64%")).toBeInTheDocument();
  expect(within(claude).getByText("Resets in 2 h 10 min")).toBeInTheDocument();
  expect(within(claude).getByRole("img", { name: "Weekly: 64% left" })).toBeInTheDocument();
  expect(within(claude).getByTestId("pace")).toHaveStyle({ insetInlineStart: "50%" });
  const lowest = screen.getByRole("region", { name: "Lowest balance" });
  expect(lowest).toHaveTextContent("64%");
  expect(lowest).toHaveTextContent("Claude · Weekly");
  // The native bar handles panel-open checks; mounting reads the cached state.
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
        provider({ id: "gemini", name: "Gemini", status: "stale", ageMinutes: 33, message: "Gemini is rate limiting usage checks.",
          limits: [limit({ name: "Daily", group: "Pro models", remaining: 35 })] }),
        provider({ id: "codex", name: "Codex", status: "none", ageMinutes: null, limits: [], message: "Signed out" }),
      ],
    }),
  });
  panel();
  const gemini = await screen.findByRole("region", { name: "Gemini" });
  expect(gemini).toHaveAttribute("data-status", "stale");
  expect(within(gemini).getByText("Stale")).toHaveAttribute("title", "Checked 33 min ago");
  expect(within(gemini).getByRole("img", { name: "Pro models · Daily: 35% left" })).toBeInTheDocument();
  expect(within(gemini).getByText("Gemini is rate limiting usage checks.")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Lowest balance" })).getByText("33 min old")).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Codex" })).toHaveTextContent("No reading. Signed out");
});

it("runs Refresh only when asked, and shows why it could not start", async () => {
  const calls = mockCommands({
    ai_usage: () => usage({ providers: [provider()] }),
    ai_usage_refresh: () => { throw "Could not start the AI usage check."; },
  });
  panel();
  const refresh = await screen.findByRole("button", { name: "Refresh" });
  expect(calls.map(({ cmd }) => cmd)).not.toContain("ai_usage_refresh");
  fireEvent.click(refresh);
  expect(await screen.findByRole("alert")).toHaveTextContent("Could not start the AI usage check.");
  expect(calls.filter(({ cmd }) => cmd === "ai_usage_refresh")).toHaveLength(1);
});

it("offers to open the Bar page instead of Refresh with no providers", async () => {
  let fail = false;
  const calls = mockCommands({
    ai_usage: () => usage({ providers: [], refresh: { configured: false, running: false } }),
    bar_open_page: () => { if (fail) throw "This window has no Workspace bar."; return null; },
  });
  panel();
  const link = await screen.findByRole("button", { name: "Bar page" });
  expect(screen.queryByRole("button", { name: "Refresh" })).not.toBeInTheDocument();
  expect(screen.getByText(/Add providers to check/)).toHaveTextContent("Add providers to check on the Bar page.");
  fireEvent.click(link);
  await waitFor(() => expect(calls.map(({ cmd }) => cmd)).toContain("bar_open_page"));
  fail = true;
  fireEvent.click(screen.getByRole("button", { name: "Bar page" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("This window has no Workspace bar.");
});

it("shows that a check is already running", async () => {
  mockCommands({
    ai_usage: () => usage({ providers: [provider()], refresh: { configured: true, running: true } }),
  });
  panel();
  expect(await screen.findByRole("button", { name: "Checking…" })).toBeDisabled();
});

it("shows a resets chip only when a provider reports resets", async () => {
  mockCommands({
    ai_usage: () => usage({
      providers: [
        provider({ id: "claude", name: "Claude", resets: 2 }),
        provider({ id: "codex", name: "Codex" }),
      ],
    }),
  });
  panel();
  const claude = await screen.findByRole("region", { name: "Claude" });
  expect(within(claude).getByText("2 resets available")).toBeInTheDocument();
  expect(within(screen.getByRole("region", { name: "Codex" })).queryByText(/available$/)).not.toBeInTheDocument();
});
