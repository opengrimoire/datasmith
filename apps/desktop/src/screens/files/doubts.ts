import type { AreaDoubt, RowChoice, RowChoices } from "../../lib/api/generated/commands.ts";

/** The kinds of rows that a person can keep, remove or set aside. They have the same names in every list. */
export const ROW_DOUBTS = [
  "hiddenRows",
  "doubtfulTotals",
  "singleCells",
] as const satisfies readonly (AreaDoubt & keyof RowChoices)[];

/** What can happen with doubtful rows. */
export const ROW_CHOICES = ["keep", "setAside", "remove"] as const satisfies readonly RowChoice[];
