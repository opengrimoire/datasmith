import { call } from "../api/client.ts";
import type { WantedColumns } from "../api/generated/commands.ts";
import type { Place } from "./place.svelte.ts";
import { workbench } from "./workbench.svelte.ts";

/**
 * Reads a file of the project another time and shows what the app proposes for it.
 *
 * @param place - What the window shows.
 * @param source - The id of the file.
 * @param wanted - Columns that no table has and that a person wants now.
 */
export async function readAgain(
  place: Place,
  source: string,
  wanted: WantedColumns | null = null,
): Promise<void> {
  let draft = null as number | null;
  await workbench.tell(async () => {
    draft = await call("read_again", { source, wanted });
  });
  if (draft === null) return;
  place.tab = "files";
  place.file = { type: "draft", id: draft };
}
