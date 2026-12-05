import { mockWindows } from "@tauri-apps/api/mocks";
import { render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { mockCommands } from "../../test/mockCommands";
import { AiUsageReadings } from "../ai-usage/AiUsageWidget";
import { provider, usage } from "../ai-usage/fixtures";
import { PanelHost } from "./PanelHost";

beforeEach(() => mockWindows("bar-local"));
afterEach(() => vi.unstubAllGlobals());

const panel = { id: "aiUsage", session: 1, width: 400, height: 640, inset: 10, lastStart: 900, overview: null } as const;

function open() {
  render(
    <AiUsageReadings>
      <PanelHost panel={panel} displayId="local" layout="capsules" trigger={null} onSwitch={() => {}} />
    </AiUsageReadings>,
  );
}

it("reports the content's height so the window fits the panel, once per change", async () => {
  const observers: (() => void)[] = [];
  vi.stubGlobal("ResizeObserver", class {
    constructor(callback: () => void) { observers.push(callback); }
    observe() {}
    disconnect() {}
  });
  let height = 412;
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(() => height);
  const calls = mockCommands({
    ai_usage: () => usage({ providers: [provider()] }),
    bar_panel_fit: () => null,
  });
  open();
  await screen.findByRole("region", { name: "Claude" });
  await waitFor(() => expect(calls).toContainEqual({ cmd: "bar_panel_fit", payload: { session: 1, height: 413 } }));
  observers.forEach((notify) => notify());
  expect(calls.filter(({ cmd }) => cmd === "bar_panel_fit")).toHaveLength(1);
  height = 300;
  observers.forEach((notify) => notify());
  await waitFor(() => expect(calls).toContainEqual({ cmd: "bar_panel_fit", payload: { session: 1, height: 301 } }));
  vi.restoreAllMocks();
});

it("stays where it opened when the bar points at the next reading, so the next panel can glide from it", async () => {
  mockCommands({ ai_usage: () => usage({ providers: [provider()] }) });
  const at = (left: number) => {
    const button = document.createElement("button");
    button.getBoundingClientRect = () => new DOMRect(left, 0, 40, 32);
    return button;
  };
  const first = at(600);
  const next = at(800);
  const view = (trigger: HTMLButtonElement) => (
    <div className="workspace-bar">
      <AiUsageReadings>
        <PanelHost panel={panel} displayId="local" layout="full" trigger={trigger} onSwitch={() => {}} />
      </AiUsageReadings>
    </div>
  );
  const { rerender } = render(view(first));
  const dialog = await screen.findByRole("dialog");
  expect(dialog.style.getPropertyValue("--panel-start")).toBe("420px");
  rerender(view(next));
  expect(dialog.style.getPropertyValue("--panel-start")).toBe("420px");
});
