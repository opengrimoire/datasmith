import { call } from "../api/client.ts";
import type { ProjectView, StepAction } from "../api/generated/commands.ts";
import { preferences } from "../settings/preferences.svelte.ts";
import { onlyOne } from "./lookup.ts";
import type { Place } from "./place.svelte.ts";
import { workbench } from "./workbench.svelte.ts";

/** The name of the table where a step looks, or an empty text when the step is not there any more. */
export function lookedIn(project: ProjectView, step: string): string {
  const steps = project.tables.flatMap((table) => table.steps);
  const action: StepAction | undefined = steps.find((one) => one.id === step)?.action;
  return action?.type === "lookup" ? action.from : "";
}

/** Opens a new step in the table where a step looks. It leaves one row of those that the step cannot tell apart. */
export function chooseOne(project: ProjectView, place: Place, step: string): void {
  // The problem can come from a step of a table that this one reads.
  const table = project.tables.find((one) => one.steps.some((each) => each.id === step));
  if (table === undefined) return;
  const where = { table: table.id, step };
  void workbench.beside(async () => {
    const input = await call("step", { ...where, language: preferences.shownLanguage });
    if (input.type === "lookup") place.write(input.table, null, onlyOne(input));
  });
}
