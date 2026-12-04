import type { AiBalance, AiSummary, AiWarning } from "./api";

/** "3 min", "2 h" or "4 d": the largest whole unit, since an age needs no more. */
export function ageText(minutes: number): string {
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 48) return `${hours} h`;
  return `${Math.floor(hours / 24)} d`;
}

/** "Checked 3 min ago", or "Never checked" when the reading has no time. */
export function checkedText(minutes: number | null): string {
  if (minutes === null) return "Checked at an unknown time";
  return minutes < 1 ? "Checked just now" : `Checked ${ageText(minutes)} ago`;
}

/** "Resets in 2 h 10 min" from the minutes left, or "Resets soon" when due. */
export function resetsText(minutes: number | null): string | null {
  if (minutes === null) return null;
  if (minutes < 1) return "Resets now";
  if (minutes < 60) return `Resets in ${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    const rest = minutes % 60;
    return rest ? `Resets in ${hours} h ${rest} min` : `Resets in ${hours} h`;
  }
  const days = Math.floor(hours / 24);
  const extra = hours % 24;
  return extra ? `Resets in ${days} d ${extra} h` : `Resets in ${days} d`;
}

const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();

/** When a limit runs out: the time if that is today, otherwise "on Saturday". */
export function runsOutText(at: number, now: Date = new Date()): string {
  const when = new Date(at * 1000);
  if (sameDay(when, now)) {
    return `at ${when.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
  }
  return `on ${when.toLocaleDateString(undefined, { weekday: "long" })}`;
}

/** "Weekly is 18% behind pace. At this rate it runs out on Saturday." */
export function warningText(warning: AiWarning, now: Date = new Date()): string {
  const head = `${warning.limit} is ${warning.behind}% behind pace.`;
  return warning.runsOutAt === null ? head : `${head} At this rate it runs out ${runsOutText(warning.runsOutAt, now)}.`;
}

/** What the bar's ring says in words, for its label. */
export function summaryText(summary: AiSummary): string {
  if (summary.percent === null) return "AI usage: no reading";
  const what = [summary.provider, summary.limit].filter(Boolean).join(" ");
  const age = summary.stale && summary.ageMinutes !== null ? `, ${ageText(summary.ageMinutes)} old` : summary.stale ? ", stale" : "";
  return `AI usage: ${summary.percent}% left${what ? ` (${what})` : ""}${age}`;
}

/** One provider's balance in words: "Claude: 64% left (Weekly), 33 min old". */
export function balanceText(balance: AiBalance): string {
  if (balance.percent === null) return `${balance.name}: no reading`;
  const age = balance.stale && balance.ageMinutes !== null ? `, ${ageText(balance.ageMinutes)} old` : balance.stale ? ", stale" : "";
  return `${balance.name}: ${balance.percent}% left${balance.limit ? ` (${balance.limit})` : ""}${age}`;
}
