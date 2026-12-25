import type { DateFormat, Reading, StepAction, StepView } from "../api/generated/commands.ts";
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

/** What a step cleans in the texts. */
function cleanText(t: Catalog, action: Extract<StepAction, { type: "clean" }>): string {
  const changes = [];
  if (action.spaces) changes.push(t.steps.cleaned.spaces);
  if (action.accents) changes.push(t.steps.cleaned.accents);
  if (action.case !== null) changes.push(t.steps.cleaned.case[action.case]);
  return t.common.list(changes);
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
      return t.steps.clean(columns, cleanText(t, action));
    case "copy":
      return t.steps.copy(columns, action.name);
    case "join":
      return t.steps.join(columns, action.name);
    case "cut":
      return t.steps.cut(columns, t.common.list(action.to));
    case "fill":
      return t.steps.fill(columns);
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
