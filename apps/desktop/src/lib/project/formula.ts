import { type ColumnHead, FUNCTIONS, type Language } from "../api/generated/commands.ts";
import { plain } from "../ui/list.ts";

/** A function that has a word. The signs such as `+` have none. */
export type FunctionName = keyof typeof FUNCTIONS;
/** All functions, in the order in which a person sees them. */
export const FUNCTION_NAMES = Object.keys(FUNCTIONS) as readonly FunctionName[];

/** A part of a text. The end does not belong to it. */
export interface Span {
  from: number;
  to: number;
}

/** What a person can put into a formula. */
export type Piece = { type: "column"; id: string; name: string } | { type: "function"; name: FunctionName };

/** The name that a person writes at this moment. */
export interface Word extends Span {
  /** The letters without the brackets. */
  text: string;
  /** True inside of square brackets, where only a column can stand. */
  isColumn: boolean;
}

type Head = Pick<ColumnHead, "id" | "name">;

const START = /[\p{L}_]/u;
const INSIDE = /[\p{L}\p{M}\p{N}_.]/u;
/** The sign that closes a text or a name, for each sign that opens one. It is the same rule as in Rust. */
const CLOSES: Readonly<Record<string, string>> = {
  '"': '"',
  "\u201c": "\u201d",
  "\u201d": "\u201d",
  "[": "]",
};

/** The texts and the names of a formula, in their order. Numbers and signs are left out. */
function* parts(text: string): Generator<Span & { opens: string }> {
  let at = 0;
  while (at < text.length) {
    const from = at;
    const letter = text.charAt(at);
    const closes = CLOSES[letter];
    if (closes !== undefined) {
      at += 1;
      // Two closing signs are one letter of the text.
      while (at < text.length && (text.charAt(at) !== closes || text.charAt(at + 1) === closes)) {
        at += text.charAt(at) === closes ? 2 : 1;
      }
      at = Math.min(at + 1, text.length);
      yield { from, to: at, opens: letter };
    } else if (START.test(letter)) {
      while (at < text.length && INSIDE.test(text.charAt(at))) at += 1;
      yield { from, to: at, opens: "" };
    } else at += 1;
  }
}

/** The name before the cursor, or `null` when the person writes something else there. */
export function wordAt(text: string, cursor: number): Word | null {
  // What stands after the cursor does not say what the person writes now.
  const before = text.slice(0, cursor);
  for (const { from, to, opens } of parts(before)) {
    if (to < cursor || (opens !== "" && opens !== "[")) continue;
    const isColumn = opens === "[";
    // A closed name is finished.
    if (isColumn && /[^\]](?:\]\])*\]$/u.test(before.slice(from))) return null;
    return { from, to, text: before.slice(from + (isColumn ? 1 : 0)), isColumn };
  }
  return null;
}

/** The columns that a formula names. */
export function usedIn(text: string, heads: readonly Head[]): string[] {
  const names = new Map<string, string>();
  for (const { id, name } of heads) names.set(name.toLowerCase(), id);
  const found = Array.from(parts(text), ({ from, to, opens }) => {
    if (opens === "") return names.get(text.slice(from, to).toLowerCase());
    return opens === "["
      ? names.get(
          text
            .slice(from + 1, to - 1)
            .replaceAll("]]", "]")
            .trim()
            .toLowerCase(),
        )
      : undefined;
  });
  return found.flatMap((id, place) => (id === undefined || found.indexOf(id) !== place ? [] : [id]));
}

/** How a column is written in a formula. */
export function columnText(name: string): string {
  return `[${name.replaceAll("]", "]]")}]`;
}

/** The word of a function in a language. */
export function functionText(name: FunctionName, language: Language): string {
  return FUNCTIONS[name][language];
}

/** The columns and functions whose name has the word. The ones that start with it come first. */
export function piecesFor(word: Word | null, heads: readonly Head[], language: Language): Piece[] {
  const columns = heads.map<Piece>(({ id, name }) => ({ type: "column", id, name }));
  if (word?.isColumn === true) return matching(word.text, columns, language);
  const all = [...columns, ...FUNCTION_NAMES.map<Piece>((name) => ({ type: "function", name }))];
  return matching(word?.text ?? "", all, language);
}

function matching(text: string, pieces: readonly Piece[], language: Language): Piece[] {
  const search = plain(text.trim());
  const named = pieces.map((piece) => ({ piece, name: plain(nameOf(piece, language)) }));
  const starts = named.filter(({ name }) => name.startsWith(search));
  const others = named.filter(({ name }) => !name.startsWith(search) && name.includes(search));
  return [...starts, ...others].map(({ piece }) => piece);
}

/** The name of a column or the word of a function. */
export function nameOf(piece: Piece, language: Language): string {
  return piece.type === "column" ? piece.name : functionText(piece.name, language);
}

/** The formula with another part, and the place of the cursor after it. */
export function withPiece(
  text: string,
  span: Span,
  piece: Piece,
  language: Language,
): { text: string; cursor: number } {
  const after = text.slice(span.to);
  const opens = piece.type === "function" && !after.startsWith("(") ? "(" : "";
  const written = piece.type === "column" ? columnText(piece.name) : nameOf(piece, language) + opens;
  // The bracket that closes the old name goes with it.
  const rest = text.charAt(span.from) === "[" && after.startsWith("]") ? after.slice(1) : after;
  return { text: text.slice(0, span.from) + written + rest, cursor: span.from + written.length };
}
