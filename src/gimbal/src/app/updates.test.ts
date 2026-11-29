import { describe, expect, it } from "vitest";
import { checkForUpdate, fakeUpdate, findUpdate } from "./updates";
import { mockCommands } from "../test/mockCommands";

describe("fakeUpdate", () => {
  it("returns the version fake_update offers", async () => {
    const calls = mockCommands({ fake_update: () => "99.0.0" });
    await expect(fakeUpdate()).resolves.toBe("99.0.0");
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update"]);
  });
});

describe("checkForUpdate", () => {
  it("offers the fake update without checking, and installing it does nothing", async () => {
    const calls = mockCommands({ fake_update: () => "99.0.0" });
    const update = await checkForUpdate();
    expect(update?.version).toBe("99.0.0");
    await update?.install();
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update"]);
  });

  it("offers the release check_update finds, which install_update installs before restarting", async () => {
    const calls = mockCommands({
      fake_update: () => null,
      check_update: () => "0.4.0",
      install_update: () => null,
      "plugin:process|restart": () => null,
    });
    const update = await checkForUpdate();
    expect(update?.version).toBe("0.4.0");
    expect(calls.map((call) => call.cmd)).toEqual(["fake_update", "check_update"]);
    await update?.install();
    expect(calls.map((call) => call.cmd)).toEqual([
      "fake_update",
      "check_update",
      "install_update",
      "plugin:process|restart",
    ]);
  });

  it("rejects with why an install failed, without restarting", async () => {
    const calls = mockCommands({
      fake_update: () => null,
      check_update: () => "0.4.0",
      install_update: () => {
        throw "The update could not be installed: bad signature";
      },
    });
    const update = await checkForUpdate();
    await expect(update?.install()).rejects.toBe("The update could not be installed: bad signature");
    expect(calls.map((call) => call.cmd)).not.toContain("plugin:process|restart");
  });

  it("offers nothing when this copy is up to date", async () => {
    mockCommands({ fake_update: () => null, check_update: () => null });
    await expect(checkForUpdate()).resolves.toBeNull();
  });

  it("rejects with why the check failed", async () => {
    mockCommands({
      fake_update: () => null,
      check_update: () => {
        throw "Could not check for updates: timed out";
      },
    });
    await expect(checkForUpdate()).rejects.toBe("Could not check for updates: timed out");
  });
});

describe("findUpdate", () => {
  it("offers what the check finds", async () => {
    mockCommands({ fake_update: () => null, check_update: () => "0.4.0" });
    await expect(findUpdate()).resolves.toMatchObject({ version: "0.4.0" });
  });

  it("stays silent when there is no Stable release yet", async () => {
    mockCommands({
      fake_update: () => null,
      check_update: () => {
        throw "Could not check for updates: 404 Not Found";
      },
    });
    await expect(findUpdate()).resolves.toBeNull();
  });

  it("stays silent when the backend cannot answer", async () => {
    mockCommands({});
    await expect(findUpdate()).resolves.toBeNull();
  });
});
