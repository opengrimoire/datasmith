/** Line breaks of other systems. A field of the window only has `\n`. */
const BREAKS = /\r\n?/g;

/** A text as a field of the window shows it. */
export function inField(text: string): string {
  return text.replace(BREAKS, "\n");
}

/** A text of a field with the line breaks that the value had before. */
export function asWritten(text: string, before: string): string {
  const [first] = before.match(BREAKS) ?? [];
  return first === undefined ? text : text.replaceAll("\n", first);
}
