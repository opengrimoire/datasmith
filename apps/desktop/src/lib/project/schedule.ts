import type { StartView, WeekdayView, WhenView } from "../api/generated/commands.ts";

/** What a person chooses first in the sentence of a schedule. */
export type ScheduleKind = "off" | "every" | "week" | "month" | "newFile";

/** The kinds, in the order of the list. */
export const KINDS = ["off", "every", "week", "month", "newFile"] as const satisfies readonly ScheduleKind[];

/** The days of a week, in the order of the list. */
export const WEEKDAYS = [
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
  "sunday",
] as const satisfies readonly WeekdayView[];

/** Every month has this day, so a run of the last days never misses a month. */
export const LAST_DAY = 28;
/** The list of minutes has one of each five. */
const MINUTE_STEP = 5;
/** The moment that a new schedule starts with. */
export const USUAL: WhenView = { days: { type: "week", day: "monday" }, hour: 8, minute: 0 };

/** The kind of a start. A project without a schedule has no start. */
export function kindOf(start: StartView | null): ScheduleKind {
  if (start === null) return "off";
  return start.type === "newFile" ? "newFile" : start.when.days.type;
}

/** The moment of a start, or the usual one when the start has none. */
export function whenOf(start: StartView | null): WhenView {
  return start?.type === "moment" ? start.when : USUAL;
}

/** A start of another kind that keeps what it can of a moment: the hour, the minute, and a day of the same kind. */
export function withKind(kind: Exclude<ScheduleKind, "off">, when: WhenView): StartView {
  if (kind === "newFile") return { type: "newFile" };
  if (kind === when.days.type) return { type: "moment", when };
  const days: WhenView["days"] =
    kind === "every" ? { type: "every" } : kind === "week" ? USUAL.days : { type: "month", day: 1 };
  return { type: "moment", when: { ...when, days } };
}

/** The minutes of the list. A minute that somebody wrote in the settings of a system stays in it. */
export function minutesWith(minute: number): number[] {
  const minutes = Array.from({ length: 60 / MINUTE_STEP }, (_, index) => index * MINUTE_STEP);
  return minutes.includes(minute) ? minutes : [...minutes, minute].sort((a, b) => a - b);
}

/** A minute as a clock writes it. */
export function minuteText(minute: number): string {
  return String(minute).padStart(2, "0");
}
