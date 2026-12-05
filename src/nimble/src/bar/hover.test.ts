import { expect, it } from "vitest";
import { hoverPanel } from "./hover";

it("finds the panel a reading opens on hover and ignores everything else", () => {
  document.body.innerHTML = `
    <button data-panel-trigger class="bar-slot bar-ai-reading"><span id="mark"></span></button>
    <button data-panel-trigger class="bar-slot bar-device-clock" id="clock"></button>
    <button data-panel-trigger class="bar-slot" id="workspace"></button>
    <button class="bar-slot bar-system-cpu" id="plain"></button>`;
  expect(hoverPanel(document.getElementById("mark"))?.id).toBe("aiUsage");
  expect(hoverPanel(document.getElementById("clock"))?.id).toBe("clock");
  expect(hoverPanel(document.getElementById("workspace"))).toBeNull();
  expect(hoverPanel(document.getElementById("plain"))).toBeNull();
  expect(hoverPanel(null)).toBeNull();
});
