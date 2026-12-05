import type { AiBalance, AiSummary, AiWarning } from "./api";

export function ageText(minutes: number): string {
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 48) return `${hours} h`;
  return `${Math.floor(hours / 24)} d`;
}

export function checkedText(minutes: number | null): string {
  if (minutes === null) return "Checked at an unknown time";
  return minutes < 1 ? "Checked just now" : `Checked ${ageText(minutes)} ago`;
}

export function resetsInText(minutes: number | null): string | null {
  if (minutes === null) return null;
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const rest = minutes % 60;
    return rest ? `${hours} h ${rest} min` : `${hours} h`;
  }
  const days = Math.floor(hours / 24);
  const extra = hours % 24;
  return extra ? `${days} d ${extra} h` : `${days} d`;
}

export function resetsText(minutes: number | null): string | null {
  const left = resetsInText(minutes);
  return left === null ? null : left === "now" ? "Resets now" : `Resets in ${left}`;
}

export function limitName(name: string, group: string | null): { main: string; window: string | null; group: string | null } {
  const hours = /^(\d+)-hour$/.exec(name);
  return hours ? { main: "Session", window: `${hours[1]} h`, group } : { main: name, window: null, group };
}

const ORDER = ["claude", "codex", "copilot", "antigravity"];
export function providerRank(id: string): number {
  const index = ORDER.indexOf(id);
  return index < 0 ? ORDER.length : index;
}

const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();

export function runsOutText(at: number, now: Date = new Date()): string {
  const when = new Date(at * 1000);
  if (sameDay(when, now)) {
    return `at ${when.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
  }
  return `on ${when.toLocaleDateString(undefined, { weekday: "long" })}`;
}

export function nextCheckText(at: number): string {
  return `Next check at ${new Date(at * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}.`;
}

export function warningText(warning: AiWarning, now: Date = new Date()): string {
  const head = `${warning.limit} is ${warning.behind}% behind pace.`;
  return warning.runsOutAt === null ? head : `${head} At this rate it runs out ${runsOutText(warning.runsOutAt, now)}.`;
}

export function summaryText(summary: AiSummary): string {
  if (summary.percent === null) return "AI usage: no reading";
  const what = [summary.provider, summary.limit].filter(Boolean).join(" ");
  const age = summary.stale && summary.ageMinutes !== null ? `, ${ageText(summary.ageMinutes)} old` : summary.stale ? ", stale" : "";
  return `AI usage: ${summary.percent}% left${what ? ` (${what})` : ""}${age}`;
}

export function balanceText(balance: AiBalance): string {
  if (balance.percent === null) return `${balance.name}: no reading`;
  const age = balance.stale && balance.ageMinutes !== null ? `, ${ageText(balance.ageMinutes)} old` : balance.stale ? ", stale" : "";
  return `${balance.name}: ${balance.percent}% left${balance.limit ? ` (${balance.limit})` : ""}${age}`;
}
