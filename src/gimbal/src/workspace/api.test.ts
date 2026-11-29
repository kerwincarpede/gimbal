import { describe, expect, it } from "vitest";
import { mockCommands } from "../test/mockCommands";
import { workspace } from "./api";

describe("workspace requests", () => {
  it("go through the one workspace_request command", async () => {
    const calls = mockCommands({ workspace_request: () => ({ profiles: true }) });
    await expect(workspace({ kind: "status" })).resolves.toEqual({ profiles: true });
    expect(calls).toEqual([{ cmd: "workspace_request", payload: { request: { kind: "status" } } }]);
  });
});
