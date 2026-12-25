import type { DateFormat, Reading } from "../../lib/api/generated/commands.ts";

/** The ways to read a date that is written with three numbers, when the year is not the first. */
export const ORDERS = ["dayFirst", "monthFirst"] as const satisfies readonly DateFormat[];
export type Order = (typeof ORDERS)[number];

/** Years that two digits can mean. */
const CENTURY = 100;

function isOrder(format: DateFormat): format is Order {
  return format === "dayFirst" || format === "monthFirst";
}

/** Whether the day or the month comes first, or `null` when no date of the column depends on it. */
export function orderOf(reading: Reading): Order | null {
  return "formats" in reading ? (reading.formats.find(isOrder) ?? null) : null;
}

/** The same reading with the other order. */
export function withOrder(reading: Reading, order: Order): Reading {
  if (!("formats" in reading)) return reading;
  const formats = reading.formats.map((format) => (isOrder(format) ? order : format));
  return { ...reading, formats: formats.filter((format, place) => formats.indexOf(format) === place) };
}

/** The same reading with years of two digits that start with another year. */
export function withFirstYear(reading: Reading, first: number): Reading {
  return "shortYears" in reading ? { ...reading, shortYears: [first, first + CENTURY - 1] } : reading;
}

/** The words of a list that a person wrote. */
export function wordsOf(text: string): string[] {
  const words = text.split(",").map((word) => word.trim());
  return words.filter((word, place) => word !== "" && words.indexOf(word) === place);
}
