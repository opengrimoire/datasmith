import type { DateFormat, Reading, StepView } from "../api/generated/commands.ts";
import type { Catalog } from "./en.ts";

/** The type of a column in words, with the order of its dates. */
export function readingText(t: Catalog, reading: Reading): string {
  const kind = t.kinds[reading.type];
  return "formats" in reading ? `${kind}, ${formatsText(t, reading.formats)}` : kind;
}

/** The forms of a date in words. */
export function formatsText(t: Catalog, formats: readonly DateFormat[]): string {
  return t.common.list(formats.map((format) => t.formats[format]));
}

/** What a step does, in a few words. */
export function stepText(t: Catalog, { action, names }: Pick<StepView, "action" | "names">): string {
  const columns = t.common.list(names);
  switch (action.type) {
    case "rename":
      return t.steps.rename(columns, action.name);
    case "remove":
      return t.steps.removeColumns(columns);
    case "clean":
      return t.steps.clean(columns);
    case "missing":
      return action.words === null
        ? t.steps.missingUnknown(columns)
        : t.steps.missing(columns, t.common.list(action.words.map(t.common.quoted)));
    case "replace":
      return t.steps.replace(columns);
    case "setType":
      return t.steps.setType(columns, t.kinds[action.to.type]);
    case "filter":
      return action.keep ? t.steps.filterKeep : t.steps.filterRemove;
    case "split":
      return t.steps.split;
  }
}
