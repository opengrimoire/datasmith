/** An entry that a key can reach. */
export interface Reachable {
  label: string;
  disabled?: boolean | undefined;
}

/** Compares texts without marks and capital letters, as a person types them. */
export function plain(text: string): string {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/**
 * The entry that a key selects in a list, or `null` when the key does nothing there.
 *
 * @param key - The name of the key.
 * @param entries - The entries of the list.
 * @param current - The selected entry, or -1.
 */
export function moveInList(key: string, entries: readonly Reachable[], current: number): number | null {
  const count = entries.length;
  const next = (from: number, step: 1 | -1): number | null => {
    for (let moved = 0, index = from; moved < count; moved++, index += step) {
      const place = ((index % count) + count) % count;
      if (entries[place]?.disabled !== true) return place;
    }
    return null;
  };
  if (key === "ArrowDown") return next(current + 1, 1);
  if (key === "ArrowUp") return next(current < 0 ? count - 1 : current - 1, -1);
  if (key === "Home") return next(0, 1);
  if (key === "End") return next(count - 1, -1);
  if (key.length !== 1 || key === " ") return null;
  const letter = plain(key);
  for (let moved = 1; moved <= count; moved++) {
    const place = (Math.max(current, -1) + moved) % count;
    const entry = entries[place];
    if (entry !== undefined && entry.disabled !== true && plain(entry.label).startsWith(letter)) return place;
  }
  return null;
}

/**
 * The entries that have all words of a search. The ones that have them in the order of the person come first, because
 * "rows into columns" and "columns into rows" are different things.
 *
 * @param search - What the person wrote.
 * @param entries - All entries.
 * @param textOf - The text of an entry.
 */
export function searched<Entry>(
  search: string,
  entries: readonly Entry[],
  textOf: (entry: Entry) => string,
): Entry[] {
  const words = plain(search.trim()).split(/\s+/);
  const phrase = words.join(" ");
  const found = entries.filter((entry) => words.every((word) => plain(textOf(entry)).includes(word)));
  const [first, last] = [true, false].map((isFirst) =>
    found.filter((entry) => plain(textOf(entry)).includes(phrase) === isFirst),
  );
  return [...(first ?? []), ...(last ?? [])];
}
