import type { DeviceBattery } from "./api";

const dateSummary = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const dayOfMonth = new Intl.DateTimeFormat(undefined, { day: "numeric" });
const longWeekday = new Intl.DateTimeFormat(undefined, { weekday: "long" });
const fullDate = new Intl.DateTimeFormat(undefined, { dateStyle: "long" });

export function clockDate(minuteMs: number) {
  return dateSummary.format(minuteMs);
}

export function duration(minutes: number) {
  const hours = Math.floor(minutes / 60);
  const remainder = minutes % 60;
  return hours === 0 ? `${remainder} min` : remainder === 0 ? `${hours} h` : `${hours} h ${remainder} min`;
}

export function batteryStatus({ power }: DeviceBattery) {
  switch (power.kind) {
    case "charging": return power.minutes === null ? "Charging · estimating time" : `Charging · about ${duration(power.minutes)} until full`;
    case "discharging": return power.minutes === null ? "On battery · estimating time" : `On battery · about ${duration(power.minutes)} left`;
    case "charged": return "Fully charged";
    case "onPower": return "On power · not charging";
  }
}

/** Walks local calendar days, not 24-hour offsets, across a daylight-saving change. */
export function currentWeek(minuteMs: number, firstWeekday: number) {
  const today = new Date(minuteMs);
  const offset = (today.getDay() - firstWeekday + 7) % 7;
  return {
    weekday: longWeekday.format(today),
    date: fullDate.format(today),
    days: Array.from({ length: 7 }, (_, index) => {
      const date = new Date(today);
      date.setHours(12, 0, 0, 0);
      date.setDate(date.getDate() - offset + index);
      return { key: date.valueOf(), label: fullDate.format(date), name: weekday.format(date), day: dayOfMonth.format(date), current: index === offset };
    }),
  };
}
