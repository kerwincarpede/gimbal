import { MODIFIER_ORDER } from "../../live-workspaces/keyBindings";
import type { DeviceBattery, DeviceClock } from "./api";

const timeZone = "UTC";
const dateSummary = new Intl.DateTimeFormat(undefined, { timeZone, weekday: "short", day: "numeric", month: "short" });
const weekday = new Intl.DateTimeFormat(undefined, { timeZone, weekday: "short" });
const dayOfMonth = new Intl.DateTimeFormat(undefined, { timeZone, day: "numeric" });
const longWeekday = new Intl.DateTimeFormat(undefined, { timeZone, weekday: "long" });
const fullDate = new Intl.DateTimeFormat(undefined, { timeZone, dateStyle: "long" });

// Shift into local civil time, then use only UTC accessors and formatters so
// the calendar agrees with the native clock even if the webview's zone is stale.
function localDate({ minuteMs, offsetSeconds }: DeviceClock) {
  return new Date(minuteMs + offsetSeconds * 1000);
}

export function clockDate(clock: DeviceClock) {
  return dateSummary.format(localDate(clock));
}

export function duration(minutes: number) {
  const hours = Math.floor(minutes / 60);
  const remainder = minutes % 60;
  return hours === 0 ? `${remainder} min` : remainder === 0 ? `${hours} h` : `${hours} h ${remainder} min`;
}

/** The panel updates on the existing clock readings, not on a second timer. */
export function awakeDuration(sinceMs: number, minuteMs: number) {
  const minutes = Math.floor((minuteMs - sinceMs) / 60_000);
  return minutes < 1 ? "less than 1 min" : duration(minutes);
}

export function batteryStatus({ power }: DeviceBattery) {
  switch (power.kind) {
    case "charging": return power.minutes === null ? "Charging · estimating time" : `Charging · about ${duration(power.minutes)} until full`;
    case "discharging": return power.minutes === null ? "On battery · estimating time" : `On battery · about ${duration(power.minutes)} left`;
    case "charged": return "Fully charged";
    case "pluggedIn": return "On power · not charging";
  }
}

/** Walks the local civil dates of this week from the system's first weekday. */
export function currentWeek(clock: DeviceClock) {
  const today = localDate(clock);
  const offset = (today.getUTCDay() - clock.firstWeekday + 7) % 7;
  return {
    weekday: longWeekday.format(today),
    date: fullDate.format(today),
    days: Array.from({ length: 7 }, (_, index) => {
      const date = new Date(today);
      date.setUTCHours(12, 0, 0, 0);
      date.setUTCDate(date.getUTCDate() - offset + index);
      return { key: date.valueOf(), label: fullDate.format(date), name: weekday.format(date), day: dayOfMonth.format(date), current: index === offset };
    }),
  };
}

const monthTitle = new Intl.DateTimeFormat(undefined, { timeZone, month: "long", year: "numeric" });
const DAY_MS = 86_400_000;

/** The ISO 8601 week number of a UTC civil date. */
export function isoWeek(date: Date) {
  const thursday = new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()));
  thursday.setUTCDate(thursday.getUTCDate() - ((thursday.getUTCDay() + 6) % 7) + 3);
  const dayOfYear = (thursday.valueOf() - Date.UTC(thursday.getUTCFullYear(), 0, 1)) / DAY_MS;
  return Math.floor(dayOfYear / 7) + 1;
}

/** "Saturday 5 December": the panel's date line, from the same civil date as the clock. */
export function todayLabel(clock: DeviceClock) {
  const date = localDate(clock);
  return `${longWeekday.format(date)} ${new Intl.DateTimeFormat(undefined, { timeZone, day: "numeric", month: "long" }).format(date)}`;
}

/** The ISO week number of the clock's local date. */
export function weekNumber(clock: DeviceClock) {
  return isoWeek(localDate(clock));
}

/** Every month shows six weeks, so the panel keeps its height as it pages. */
const CALENDAR_WEEKS = 6;

/**
 * The month `months` away from today, in six whole weeks from Monday, so each
 * row is one ISO week. Each week carries the ISO number of its Thursday.
 */
export function monthCalendar(clock: DeviceClock, months = 0) {
  const today = localDate(clock);
  const first = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth() + months, 1, 12));
  const month = first.getUTCMonth();
  const start = new Date(first);
  start.setUTCDate(1 - ((first.getUTCDay() + 6) % 7));
  const weeks: { number: number; days: { key: number; label: string; day: string; inMonth: boolean; current: boolean }[] }[] = [];
  for (let cursor = start; weeks.length < CALENDAR_WEEKS;) {
    const days = Array.from({ length: 7 }, (_, index) => {
      const date = new Date(cursor);
      date.setUTCDate(cursor.getUTCDate() + index);
      return {
        key: date.valueOf(),
        label: fullDate.format(date),
        day: dayOfMonth.format(date),
        inMonth: date.getUTCMonth() === month,
        current: date.getUTCFullYear() === today.getUTCFullYear() && date.getUTCMonth() === today.getUTCMonth() && date.getUTCDate() === today.getUTCDate(),
      };
    });
    const thursday = new Date(cursor);
    thursday.setUTCDate(cursor.getUTCDate() + 3);
    weeks.push({ number: isoWeek(thursday), days });
    cursor = new Date(cursor);
    cursor.setUTCDate(cursor.getUTCDate() + 7);
  }
  return {
    title: monthTitle.format(first),
    weekdays: weeks[0].days.map(({ key }) => weekday.format(new Date(key))),
    weeks,
  };
}

/**
 * A registered chord with its modifiers in Nimble's order. global-hotkey
 * writes `shift+control+alt+super+KeyC`; Keys shows control, alt, shift, super.
 */
export function orderedChord(chord: string) {
  const parts = chord.split("+");
  const main = parts.pop() ?? "";
  const rank = (part: string) => {
    const index = MODIFIER_ORDER.indexOf(part.toLowerCase());
    return index < 0 ? MODIFIER_ORDER.length : index;
  };
  return [...parts.sort((a, b) => rank(a) - rank(b)), main].join("+");
}
