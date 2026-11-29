import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { unavailableTargets } from "../runtime/types";
import { mockCommands } from "../test/mockCommands";
import OverlayWindow from "./OverlayWindow";
import { newActionId, replaceAt } from "./tree";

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
});

describe("menu tree helpers", () => {
  it("makes distinct IDs and leaves other branches alone", () => {
    expect(newActionId()).not.toEqual(newActionId());
    const tree = [{ type: "submenu" as const, key: "a", label: "A", items: [] }];
    expect(replaceAt(tree, ["b"], [])).toEqual(tree);
  });
});
