import type { ColumnHead, PairInput, SpellingGroup, StepInput } from "../api/generated/commands.ts";

export type ReplaceInput = Extract<StepInput, { type: "replace" }>;
/** A value of a group, with the number of its cells. */
export interface Spelling {
  text: string;
  cells: number;
  /** True when the step writes it like the main one. */
  joined: boolean;
}
/** A group as the person sees it. */
export interface Line {
  main: Omit<Spelling, "joined">;
  others: Spelling[];
  /** True when only the way to write is different, and not the letters. */
  isSure: boolean;
}

/** Spaces that nobody sees in a list: at the ends, several together, and the characters without a width. */
const UNSEEN = /^\s+|\s+$|\s{2,}|[^\S ]|[\u{ad}\u{200b}-\u{200f}\u{2060}\u{feff}]/gu;

/** A value with a point for each character that nobody sees, so two values never look the same. */
export function visible(text: string): string {
  return text.replaceAll(UNSEEN, (found) => "·".repeat(Array.from(found).length));
}

/** True for the columns that can have several spellings. */
export function hasSpellings(head: Pick<ColumnHead, "kind">): boolean {
  return head.kind.type === "raw" || head.kind.type === "text";
}

/** A step for a column, before the person joined something. */
export function spellingsOf(column: string, heads: readonly Pick<ColumnHead, "id" | "kind">[]): ReplaceInput {
  const isUsable = heads.some((head) => head.id === column && hasSpellings(head));
  return { type: "replace", column: isUsable ? column : "", pairs: [] };
}

/** The groups with what the step does with them. The main value is the one that the person chose, or the proposal. */
export function linesOf(pairs: readonly PairInput[], groups: readonly SpellingGroup[]): Line[] {
  const targets = new Map(pairs.map((pair) => [pair.from, pair.to]));
  return groups.map((group) => {
    const all = [{ text: group.main, cells: group.cells }, ...group.others];
    const chosen = all.map(({ text }) => targets.get(text)).find((to) => to !== undefined);
    const main = all.find(({ text }) => text === chosen) ?? { text: group.main, cells: group.cells };
    const others = all.filter(({ text }) => text !== main.text);
    return {
      main: { text: main.text, cells: main.cells },
      others: others.map(({ text, cells }) => ({ text, cells, joined: targets.has(text) })),
      isSure: group.others.every((other) => other.alike !== "letters"),
    };
  });
}

/** The pairs after the person joined some values of a group, and only these, with one of its values. */
export function withJoined(
  pairs: readonly PairInput[],
  line: Line,
  main: string,
  joined: readonly string[],
): PairInput[] {
  const own = new Set([line.main.text, ...line.others.map(({ text }) => text)]);
  const rest = pairs.filter((pair) => !own.has(pair.from));
  const news = joined.filter((text) => text !== main).map((from) => ({ from, stored: null, to: main }));
  return [...rest, ...news];
}

/** The pairs after the person wants another value of a group as the main one. The others follow it. */
export function withMain(pairs: readonly PairInput[], line: Line, main: string): PairInput[] {
  const joined = line.others.filter((other) => other.joined).map(({ text }) => text);
  const all = joined.length > 0 ? joined : line.others.map(({ text }) => text);
  return withJoined(pairs, line, main, [line.main.text, ...all]);
}

/** The pairs after the person joined all values of some groups. */
export function withAll(pairs: readonly PairInput[], lines: readonly Line[]): PairInput[] {
  let all = [...pairs];
  for (const line of lines) {
    const texts = line.others.map(({ text }) => text);
    all = withJoined(all, line, line.main.text, texts);
  }
  return all;
}
