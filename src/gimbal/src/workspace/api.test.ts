import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { workspace } from "./api";

describe("workspace requests", () => {
  it("go through the one workspace_request command", async () => {
    const calls = mockCommands({
      workspace_request: ({ request }) => {
        if (request.kind === "status") return { profiles: true };
        if (request.kind === "displays") {
          return { platform: "linux", displays: [], wayland: true, unavailable: "Wayland" };
        }
        throw new Error(`Unexpected ${request.kind}`);
      },
    });
    await expect(workspace({ kind: "status" })).resolves.toEqual({ profiles: true });
    await expect(workspace({ kind: "displays" })).resolves.toMatchObject({ wayland: true });
    expect(calls).toEqual([
      { cmd: "workspace_request", payload: { request: { kind: "status" } } },
      { cmd: "workspace_request", payload: { request: { kind: "displays" } } },
    ]);
  });
});
