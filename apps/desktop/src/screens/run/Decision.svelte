<!--
  @component
  What the last run needs from the person, with its answers. The database did not change.
-->
<script lang="ts">
  import type { DecisionView, ProjectView } from "../../lib/api/generated/commands.ts";
  import type { System } from "../../lib/api/system.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { editStep } from "../../lib/project/edit.ts";
  import { chooseOne, lookedIn } from "../../lib/project/repeated.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { problemText } from "../../lib/text/problem.ts";
  import { stepText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";

  interface Props {
    decision: DecisionView;
    project: ProjectView;
    place: Place;
    /** The name of the file of the database. */
    database: string;
    /** The number that accepts this decision, when a person can. */
    asked: number | null;
    /** Starts another run. With a number it accepts that decision. */
    onsave: (accept: number | null) => void;
    /** Chooses another file for the database. */
    onplace: () => void;
    /** Gives each row of a table a number. */
    onnumber: (table: string) => void;
  }

  const { decision, asked, project, place, database, onsave, onplace, onnumber }: Props = $props();

  const t = $derived(preferences.t);
  const source = $derived(sourceOf(decision));
  const table = $derived(
    "table" in decision ? project.tables.find((table) => table.id === decision.table) : undefined,
  );

  /** The file that a decision is about. */
  function sourceOf(decision: DecisionView): ProjectView["sources"][number] | undefined {
    if ("source" in decision) return project.sources.find((source) => source.id === decision.source);
    if (!("area" in decision)) return undefined;
    return project.sources.find((source) => source.areas.some((area) => area.id === decision.area));
  }

  /** What the button says that accepts a decision about a file. */
  const accept = $derived.by(() => {
    switch (decision.type) {
      case "letters":
        return t.run.readAsBefore;
      case "fewRows":
        return t.run.saveFewer;
      case "rowsOutside":
        return t.run.withoutRows;
      case "moreTables":
        return t.run.withoutTables;
      default:
        return null;
    }
  });

  /** Values of a file that only fit the other way to read them. */
  function otherWay(file: string, id: string): string {
    const step = table?.steps.find((step) => step.id === id);
    const type = step?.action.type === "setType" ? step.action.to.type : null;
    const isDate = type === "date" || type === "dateTime";
    const column = step?.names[0] ?? "";
    return isDate ? t.run.otherOrder(file, column) : t.run.otherMark(file, column);
  }

  const text = $derived.by(() => {
    const file = source?.name ?? "";
    const name = table?.name ?? "";
    switch (decision.type) {
      case "questions":
        return t.run.questions(decision.count);
      case "file":
        return `${t.run.file(file)} ${problemText(t, decision.problem)}`;
      case "letters":
        return t.run.letters(file, decision.damaged);
      case "unclear":
        return t.run.unclear(file);
      case "rowsOutside":
        return t.run.rowsOutside(file, decision.now, decision.before);
      case "moreTables":
        return t.run.moreTables(file, decision.now, decision.before);
      case "otherWay":
        return otherWay(file, decision.step);
      case "noTable":
        return t.run.noTable(file);
      case "noColumns":
        return t.run.noColumns(file, t.common.list(decision.columns));
      case "fewRows":
        return t.run.fewRows(file, decision.now, decision.before);
      case "misfits":
        return t.run.misfits(name, decision.rows);
      case "rule":
        return t.rules.stopped(name, decision.rows, ruleOf(decision.step));
      case "key":
        return t.run.repeatedRows(decision.rows, name);
      case "notUnique":
        return t.lookup.repeated(lookedIn(project, decision.step), decision.rows);
      case "several":
        return t.run.several(name, decision.rows);
      case "resultTooLarge":
        return t.run.tooLarge(name);
      case "destination":
        return decision.changed ? t.run.changedDatabase(database) : t.run.otherDatabase(database);
    }
  });

  /** What a rule asks for, as the list of steps says it. */
  function ruleOf(id: string): string {
    const step = table?.steps.find((step) => step.id === id);
    if (table === undefined || step === undefined) return "";
    return stepText(t, step, { columns: table.columns, marks: preferences.marks });
  }

  function seeFile(): void {
    if (source === undefined) return;
    place.file = { type: "source", id: source.id };
    place.tab = "files";
  }

  /** Shows the rows that a step takes. */
  function seeTaken(table: string, step: string): void {
    place.open(table);
    place.view = { type: "taken", by: { type: "step", step } };
  }

  /** Shows the values that a step cannot read. */
  function seeRows(step: string): void {
    if (table === undefined) return;
    const column = table.steps.find((one) => one.id === step)?.columns[0];
    place.open(table.id);
    // A later step can take the column away. Then only the rows that the step takes can be shown.
    const isThere = table.columns.some((one) => one.id === column);
    if (column !== undefined && isThere) place.view = { type: "cells", column, kind: "doesNotFit" };
    else seeTaken(table.id, step);
  }

  function chooseFile(): void {
    const id = source?.id;
    if (id === undefined) return;
    void workbench.choose(
      async (system: System) => (await system.chooseFiles())[0],
      (path: string) => workbench.act("place_source", { source: id, path }),
    );
  }
</script>

<section class="flex max-w-[68ch] flex-col items-start gap-2 border-l-2 border-problem pl-3">
  <p role="status">{text}</p>
  <div class="flex flex-wrap gap-1">
    {#if decision.type === "file"}
      <Button onclick={() => onsave(null)}>{t.common.retry}</Button>
      <Button onclick={chooseFile}>{t.files.choosePlace}</Button>
    {:else if decision.type === "noTable" || decision.type === "noColumns" || decision.type === "unclear"}
      <Button onclick={seeFile}>{t.run.seeFile}</Button>
    {:else if accept !== null}
      <Button onclick={() => onsave(asked)}>{accept}</Button>
      <Button onclick={seeFile}>{t.run.seeFile}</Button>
    {:else if decision.type === "otherWay"}
      {const step = $derived(decision.step)}
      <Button onclick={() => seeRows(step)}>{t.run.seeRows}</Button>
      <Button onclick={() => onsave(asked)}>{t.run.readAsBefore}</Button>
    {:else if decision.type === "misfits"}
      {const step = $derived(decision.step)}
      <Button onclick={() => seeRows(step)}>{t.run.seeRows}</Button>
    {:else if decision.type === "rule"}
      {const { table, step } = $derived(decision)}
      <Button onclick={() => seeTaken(table, step)}>{t.run.seeRows}</Button>
      <Button onclick={() => editStep(place, { table, step })}>{t.steps.change}</Button>
    {:else if decision.type === "notUnique"}
      {const step = $derived(decision.step)}
      <Button onclick={() => chooseOne(project, place, step)}>{t.lookup.chooseOne}</Button>
    {:else if decision.type === "resultTooLarge" || decision.type === "several"}
      {const { table, step } = $derived(decision)}
      <Button onclick={() => editStep(place, { table, step })}>{t.steps.change}</Button>
    {:else if decision.type === "key"}
      {const id = $derived(decision.table)}
      <Button onclick={() => onnumber(id)}>{t.run.useNumber}</Button>
    {:else if decision.type === "destination"}
      <Button kind="danger" onclick={() => onsave(asked)}>{t.run.replace}</Button>
      <Button onclick={onplace}>{t.run.otherPlace}</Button>
    {:else}
      <Button onclick={() => place.openQuestion()}>{t.run.answer}</Button>
    {/if}
  </div>
</section>
