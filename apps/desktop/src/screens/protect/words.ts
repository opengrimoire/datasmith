import type {
  AboutName,
  BlockView,
  ClassName,
  ColumnName,
  CopyView,
  IdentifierName,
  MethodName,
  PeopleColumn,
  PeriodName,
  ProjectView,
  ProtectionView,
  RelatedView,
  RemainsView,
  StillView,
  WayName,
  WhoName,
} from "../../lib/api/generated/commands.ts";

/** The kinds of identifiers, in the order of the list. */
export const IDENTIFIERS: readonly IdentifierName[] = [
  "name",
  "firstName",
  "surname",
  "email",
  "phone",
  "address",
  "code",
  "curp",
  "rfc",
  "nss",
  "clabe",
  "card",
  "iban",
  "ip",
  "coordinates",
  "company",
];

/** The classes that are not an identifier. */
export const CLASSES: readonly Exclude<ClassName, "identifies">[] = [
  "describes",
  "sensitive",
  "freeText",
  "other",
];

/** The periods, from the most exact one. */
export const PERIODS: readonly PeriodName[] = ["month", "quarter", "year", "fiveYears", "tenYears"];

/** What a column says, as one value of a list: an identifier has its own entry. */
export type AboutValue = Exclude<ClassName, "identifies"> | IdentifierName | "identifies";

/** The entry of the list for what a column says. */
export function valueOf(about: AboutName): AboutValue {
  return about.class === "identifies" ? (about.identifier ?? "identifies") : about.class;
}

/** What an entry of the list says about a column. */
export function aboutOf(value: AboutValue): AboutName {
  if (value === "identifies") return { class: "identifies", identifier: null };
  const other = CLASSES.find((one) => one === value);
  if (other !== undefined) return { class: other, identifier: null };
  const identifier = IDENTIFIERS.find((one) => one === value);
  return { class: "identifies", identifier: identifier ?? null };
}

/** What a list has for who the rows are about. */
export function whoValue(who: WhoName | null): string {
  if (who === null) return "";
  if (who.type === "nobody") return "nobody";
  return who.type === "column" ? `column ${who.column}` : `through ${who.relation}`;
}

/** Who an entry of that list is. */
export function whoOf(value: string): WhoName | null {
  const [type, id] = value.split(" ");
  if (type === "nobody") return { type };
  if (id === undefined) return null;
  if (type === "column") return { type, column: id };
  return type === "through" ? { type, relation: id } : null;
}

/** The size of a group that suits a number: 10 for 47, and 10,000 for 18,500. */
export function sizeFor(example: string | null): string {
  const digits = /^-?0*(\d+)/.exec(example ?? "")?.[1]?.length ?? 2;
  return `1${"0".repeat(Math.max(digits - 1, 0))}`;
}

/** The method that a way starts with. The person can change its details after that. */
export function methodOf(way: WayName, column: Pick<PeopleColumn, "before">): MethodName {
  switch (way) {
    case "period":
      return { type: way, to: "year" };
    case "range":
      return { type: way, size: sizeFor(column.before), least: null, most: null };
    case "start":
      return { type: way, letters: 2 };
    default:
      return { type: way };
  }
}

/** The columns that a problem is about. A copy cannot leave while they stay as they are. */
export function columnOf(block: BlockView): ColumnName | null {
  return "column" in block && typeof block.column === "object" ? block.column : null;
}

/** Why the copy cannot be saved now, or `null` when it can. */
export type Reason =
  | { type: "leftovers" | "blocks"; count: number }
  | { type: "place" | "questions" }
  /** The app still measures, and says it in another place. */
  | { type: "waits" };

/** Finds why the copy cannot be saved. The first reason is the one that the person can solve first. */
export function whyNot(
  view: ProtectionView,
  copy: CopyView,
  project: Pick<ProjectView, "questions">,
): Reason | null {
  if (project.questions > 0) return { type: "questions" };
  if (view.waits || view.saves || view.remains === null) return { type: "waits" };
  const { blocks } = view.remains;
  const leftovers = new Set(
    blocks.flatMap((block) => (block.type === "leftover" ? [block.column.column] : [])),
  );
  if (leftovers.size > 0) return { type: "leftovers", count: leftovers.size };
  if (blocks.length > 0) return { type: "blocks", count: blocks.length };
  return copy.place === null || copy.place === "" ? { type: "place" } : null;
}

/** The text of one variant of a union. */
export function textOf<Union extends { type: string }>(
  texts: { [Name in Union["type"]]: (item: Extract<Union, { type: Name }>) => string },
  item: Union,
): string {
  // The key and the argument have the same variant, which the compiler cannot follow.
  return (texts[item.type as Union["type"]] as (item: Union) => string)(item);
}

/**
 * What a copy says about the use of its data: first what changed, then what stayed. A column without any value says
 * nothing.
 */
export function usefulOf({ still, related }: RemainsView): { still: StillView[]; related: RelatedView[] } {
  const filled = still.filter(({ different: [before] }) => before > 0);
  const changed = ({ different, average }: StillView): boolean =>
    different[0] !== different[1] || (average !== null && average[0] !== average[1]);
  const moved = ({ together: [before, after] }: RelatedView): boolean => Math.abs(before - after) >= 0.005;
  return {
    still: [...filled.filter(changed), ...filled.filter((one) => !changed(one))],
    related: [...related.filter(moved), ...related.filter((one) => !moved(one))],
  };
}
