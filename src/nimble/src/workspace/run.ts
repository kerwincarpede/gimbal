import type { Activation, ItemProgress } from "./api";
import { EXCLUDED_LABEL } from "./rules";

export type Tone = "" | "opening" | "ok" | "hand" | "fail" | "skip";

/** Each item's state as the tick rail and the list show it. */
export function itemState(item: ItemProgress, restore: boolean): { tone: Tone; text: string } {
  const placed = item.placements?.find((placement) => placement.state !== "skipped");
  const skipped = item.placements?.find((placement) => placement.state === "skipped");
  const where = placed
    ? placed.state === "fallback"
      ? " · fallback display"
      : placed.state === "preserved"
        ? " · kept in place"
        : ` · ${placed.message.replace(/^Window restored on (.*)\.$/, "placed on $1")}`
    : "";
  const slotWarn = !restore && skipped ? ` · ${skipped.message}` : "";
  // An excluded app opens, but Nimble never positions it; its tick stays grey.
  const excluded = !placed && skipped?.message === EXCLUDED_LABEL;
  if (excluded && ["completed", "reused", "alreadyRequested", "handedOff"].includes(item.result.state)) {
    return { tone: "skip", text: restore ? EXCLUDED_LABEL : `✓ Opened · ${EXCLUDED_LABEL}` };
  }
  switch (item.result.state) {
    case "pending":
      return { tone: "", text: "Waiting" };
    case "running":
      return { tone: "opening", text: "Opening…" };
    case "completed":
      return { tone: "ok", text: restore ? `✓ Placed${where.replace(" · placed", "")}` : `✓ Opened${where}` };
    case "reused":
      return { tone: skipped ? "skip" : "ok", text: `✓ Already running${where}${slotWarn}` };
    case "alreadyRequested":
      return { tone: skipped ? "skip" : "ok", text: `✓ Already opening${where}${slotWarn}` };
    case "handedOff":
      return { tone: skipped ? "skip" : "hand", text: `↗ Handed to the system${where}${slotWarn}` };
    case "skipped":
      return { tone: "skip", text: "Skipped · stays as is" };
    case "unavailable":
      return {
        tone: "skip",
        text: restore && skipped
          ? (excluded ? EXCLUDED_LABEL : `! ${skipped.message}`)
          : "Skipped · not set up here",
      };
    case "cancelled":
      return { tone: "skip", text: "Skipped" };
    case "failed":
      return { tone: "fail", text: `! Failed · ${item.result.reason}` };
  }
}

/** How many items have an answer, for the rails. */
export function settledCount(activation: Activation): number {
  return activation.items.filter(({ result }) => result.state !== "pending" && result.state !== "running").length;
}

/** "Client work is ready · 4 of 4", or what went wrong. */
export function runSummary(activation: Activation): { text: string; bad: boolean } {
  const total = activation.items.length;
  const opened = activation.items.filter(({ result }) => ["completed", "reused", "handedOff", "alreadyRequested"].includes(result.state)).length;
  const failed = activation.items.filter(({ result }) => result.state === "failed").length;
  const skipped = activation.items.filter(({ result }) => result.state === "cancelled" || result.state === "unavailable" || result.state === "skipped").length;
  if (activation.state === "cancelled") {
    return { text: `Cancelled · ${opened} opened, ${skipped} skipped. Anything already open stays open.`, bad: true };
  }
  if (activation.mode === "restore") {
    const layout = activation.layout;
    return { text: layout ? layout.message : `${activation.profileName}'s windows are in place`, bad: !!layout && layout.state !== "restored" };
  }
  const doneCount = activation.mode === "switch" ? opened + activation.items.filter(({ result }) => result.state === "skipped").length : opened;
  const parts = [`${activation.profileName} is ready · ${doneCount} of ${total}`];
  if (failed) parts.push(`${failed} problem${failed === 1 ? "" : "s"}`);
  const unavailableCount = activation.items.filter(({ result }) => result.state === "cancelled" || result.state === "unavailable").length;
  const reportedSkipped = activation.mode === "switch" ? unavailableCount : skipped;
  if (reportedSkipped) parts.push(`${reportedSkipped} skipped`);
  const layoutIssue = activation.layout && activation.layout.state !== "restored" ? activation.layout.message : null;
  return { text: [parts.join(" · "), layoutIssue].filter(Boolean).join(". "), bad: failed > 0 || !!layoutIssue };
}

