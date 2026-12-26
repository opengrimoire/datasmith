import type { DraftFileView } from "../../lib/api/generated/commands.ts";

/**
 * True when a person can take a file or leave it out. Nothing can make the other files enter: they have to change in
 * the folder.
 */
export function canChoose(file: DraftFileView): boolean {
  return ["used", "out", "already"].includes(file.state.type);
}

/** The files that cannot enter first, because they need a look. A choice does not move a file. */
export function inOrder(files: readonly DraftFileView[]): DraftFileView[] {
  const needsLook = (file: DraftFileView): boolean => !["used", "out"].includes(file.state.type);
  return [...files.filter(needsLook), ...files.filter((file) => !needsLook(file))];
}
