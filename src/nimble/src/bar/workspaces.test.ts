import { expect, it } from "vitest";
import { workspaceSlots } from "./workspaces";

const row = (name: string, displayId: string, position: number) =>
  ({ name, displayId, focused: false, showing: false, windows: 1, position });

it("labels named Workspaces by their configured position across displays", () => {
  const external = [row("Web", "external", 3), row("Chat", "external", 4)];
  expect(workspaceSlots(external, "external").map((slot) => slot.number)).toEqual(["3", "4"]);
  const builtIn = [row("Mail", "built-in", 1), row("Code", "built-in", 2)];
  expect(workspaceSlots(builtIn, "built-in").map((slot) => slot.number)).toEqual(["1", "2"]);
  // A numeric name is its own label.
  expect(workspaceSlots([row("7", "external", 3)], "external")[0].number).toBe("7");
});
