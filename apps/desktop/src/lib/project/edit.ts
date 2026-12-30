import { call } from "../api/client.ts";
import { preferences } from "../settings/preferences.svelte.ts";
import type { Place } from "./place.svelte.ts";
import { workbench } from "./workbench.svelte.ts";

/** Opens the form of a step. The values that it has are private, so they are asked for only now. */
export function editStep(place: Place, where: { table: string; step: string }): void {
  void workbench.beside(async () => {
    const input = await call("step", { ...where, language: preferences.shownLanguage });
    place.write(where.table, where.step, input);
  });
}
