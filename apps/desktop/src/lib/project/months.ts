import type { Language } from "../api/generated/commands.ts";

/** The languages of the headers that the app understands. */
const LANGUAGES: readonly Language[] = ["en", "es"];

/** The words of a text without capital letters and accents. */
function words(text: string): string[] {
  const plain = text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  return plain.split(/[^\p{L}]+/u).filter((word) => word !== "");
}

/** The names of the months in a language, complete and short. */
function monthsOf(language: Language): string[] {
  const formats = (["long", "short"] as const).map(
    (month) => new Intl.DateTimeFormat(language, { month, timeZone: "UTC" }),
  );
  const starts = Array.from({ length: 12 }, (_, month) => Date.UTC(2000, month, 1));
  return formats.flatMap((format) => starts.flatMap((start) => words(format.format(start))));
}

const MONTHS: ReadonlySet<string> = new Set(LANGUAGES.flatMap(monthsOf));

/** True when each of the names has a month, such as `January` or `Ventas ene`. */
export function areMonths(names: readonly string[]): boolean {
  return names.length > 1 && names.every((name) => words(name).some((word) => MONTHS.has(word)));
}
