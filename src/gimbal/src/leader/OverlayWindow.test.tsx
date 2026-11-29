import { act, fireEvent, render, screen } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import OverlayWindow from "./OverlayWindow";
import { newActionId, replaceAt } from "./tree";

const saved = (label: string) => ({
  folder: "/c",
  revision: label,
  recoveredFrom: null,
  document: {
    version: 1,
    namespaces: {
      leader: {
        helpMode: "always",
        items: [{ type: "action", key: "t", action: { id: "t", label, targets: unavailableTargets() } }],
      },
    },
  },
});

describe("OverlayWindow", () => {
  it("loads the saved menus into the overlay", async () => {
    mockCommands({
      runtime_request: () => ({
        folder: "/c",
        revision: "r",
        recoveredFrom: null,
        document: {
          version: 1,
          namespaces: {
            leader: {
              helpMode: "always",
              items: [{ type: "action", key: "t", action: { id: "t", label: "Terminal", targets: unavailableTargets() } }],
            },
          },
        },
      }),
    });
    render(<OverlayWindow />);
    expect(await screen.findByText("Terminal")).toBeInTheDocument();
  });

  it("reloads the menus on every activation, without waiting for window focus", async () => {
    let label = "Terminal";
    mockCommands({ runtime_request: () => saved(label) });
    render(<OverlayWindow />);
    expect(await screen.findByText("Terminal")).toBeInTheDocument();
    label = "Browser";
    await act(async () => {
      await emit("leader://activate");
    });
    expect(await screen.findByText("Browser")).toBeInTheDocument();
  });

  it("keeps the targeted submenu snapshot when an older load finishes", async () => {
    let finishLoad: (snapshot: ReturnType<typeof saved>) => void = () => {};
    const oldLoad = new Promise<ReturnType<typeof saved>>((resolve) => { finishLoad = resolve; });
    const calls = mockCommands({
      runtime_request: () => oldLoad,
      leader_request: () => null,
    });
    render(<OverlayWindow />);
    await act(async () => {
      await emit("leader://activate", {
        revision: "rev-2",
        path: ["w"],
        config: {
          helpMode: "always",
          helpDelayMs: 2000,
          items: [
            {
              type: "submenu",
              key: "w",
              label: "Work",
              items: [{ type: "action", key: "d", action: { id: "d", label: "Docs", targets: unavailableTargets() } }],
            },
          ],
        },
      });
    });
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
      finishLoad(saved("Terminal"));
    });
    expect(screen.getByRole("navigation", { name: "Menu path" })).toHaveTextContent("Leader › Work");
    expect(screen.getByRole("list", { name: "Options" })).toHaveTextContent("Docs");
    expect(screen.queryByText("Terminal")).not.toBeInTheDocument();
    fireEvent.keyDown(screen.getByRole("dialog", { name: "Leader menu" }), { key: "d" });
    expect(calls).toContainEqual({
      cmd: "leader_request",
      payload: { request: { kind: "run", keys: ["w", "d"], revision: "rev-2" } },
    });
  });
});

describe("menu tree helpers", () => {
  it("makes distinct IDs and leaves other branches alone", () => {
    expect(newActionId()).not.toEqual(newActionId());
    const tree = [{ type: "submenu" as const, key: "a", label: "A", items: [] }];
    expect(replaceAt(tree, ["b"], [])).toEqual(tree);
  });
});
