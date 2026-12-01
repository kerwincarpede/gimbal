import type { ActivityEntry } from "./api";

/** "Today 09:12", "Yesterday 18:40" or "Mon 3 Nov 09:12". */
export function when(at: number, now = Date.now()): string {
  const date = new Date(at);
  const time = date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((day(new Date(now)) - day(date)) / 86_400_000);
  if (days === 0) return `Today ${time}`;
  if (days === 1) return `Yesterday ${time}`;
  return `${date.toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" })} ${time}`;
}

/** What one run did, in a few words. */
export function activityText(entry: ActivityEntry): { text: string; tone: "" | "warn" | "info" } {
  if (entry.state === "cancelled") return { text: `Cancelled after ${entry.done} opened`, tone: "warn" };
  if (entry.mode === "restore") return { text: entry.note ?? "Windows rearranged", tone: entry.note ? "warn" : "" };
  const base = entry.mode === "switch" ? `Switched · ${entry.done} of ${entry.total} ready` : `${entry.done} of ${entry.total} opened`;
  if (!entry.note) return { text: base, tone: "" };
  return { text: `${base} · ${entry.note}`, tone: entry.done < entry.total ? "warn" : "info" };
}

