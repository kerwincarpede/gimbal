import { describe, expect, it } from "vitest";
import { displayPreference, matchDisplay, type Displays } from "./presentation";

const main: Displays[number] = {
  id: "laptop", name: "Retina Display", primary: true, builtIn: true,
  workArea: { x: 0, y: 0, width: 1200, height: 800 },
};
const external: Displays[number] = {
  id: "original", name: "Écran Pro", primary: false,
  workArea: { x: 1200, y: 0, width: 1920, height: 1080 },
};

describe("Workspace display preferences", () => {
  it("saves the name and finds it when the display comes back with a new ID", () => {
    const preference = displayPreference(external, [main, external]);
    const reconnected = { ...external, id: "reconnected" };
    expect(preference).toBe("Écran Pro");
    expect(matchDisplay(preference, [main, reconnected])).toBe(reconnected);
    expect(matchDisplay("écran", [main, reconnected])).toBe(reconnected);
    expect(matchDisplay(external.id, [main, external])).toBe(external);
    expect(displayPreference(main, [main, external])).toBe("built-in");
  });

  it("keeps distinct IDs for duplicate labels and does not resolve an ambiguous name", () => {
    const twin = { ...external, id: "twin", name: " éCRAN PRO " };
    const displays = [main, external, twin];
    expect(displayPreference(twin, displays)).toBe("twin");
    expect(displayPreference(external, displays)).toBe("original");
    expect(matchDisplay("Écran Pro", displays)).toBeUndefined();
    expect(matchDisplay("écran", displays)).toBeUndefined();
    expect(matchDisplay("twin", displays)).toBe(twin);
    const blank = { ...twin, name: " " };
    expect(displayPreference(blank, [main, blank])).toBe("twin");
  });
});
