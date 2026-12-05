import { expect, it } from "vitest";
import { capsuleGroups } from "./capsules";

const right = ["cpu", "memory", "cup", "battery", "volume", "clock"];

it("groups neighbouring readings of a kind, as the studio's Grouped and Tabs do", () => {
  expect(capsuleGroups(right, "grouped")).toEqual([["cpu", "memory"], ["cup", "battery", "volume"], ["clock"]]);
  expect(capsuleGroups(right, "tabs")).toEqual(capsuleGroups(right, "grouped"));
  expect(capsuleGroups(["frontApp", "ai"], "grouped")).toEqual([["frontApp"], ["ai"]]);
});

it("gives each reading a capsule in Single and the whole side one in Tray", () => {
  expect(capsuleGroups(["cpu", "memory"], "separate")).toEqual([["cpu"], ["memory"]]);
  expect(capsuleGroups(right, "tray")).toEqual([right]);
  expect(capsuleGroups([], "tray")).toEqual([]);
});
