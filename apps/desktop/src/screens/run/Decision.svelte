<!--
  @component
  What the last run needs from the person, with its answers. The database did not change.
-->
<script lang="ts">
  import type { DecisionView, ProjectView } from "../../lib/api/generated/commands.ts";
  import { system } from "../../lib/api/system.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { problemText } from "../../lib/text/problem.ts";
  import Button from "../../lib/ui/Button.svelte";

  interface Props {
    decision: DecisionView;
    project: ProjectView;
    place: Place;
    /** The name of the file of the database. */
    database: string;
    /** Starts another run. With `true` it accepts what this decision says. */
    onsave: (accept: boolean) => void;
    /** Chooses another file for the database. */
    onplace: () => void;
    /** Gives each row of a table a number. */
    onnumber: (table: string) => void;
  }

  const { decision, project, place, database, onsave, onplace, onnumber }: Props = $props();

  const t = $derived(preferences.t);
  const busy = $derived(workbench.attempt.busy);
  const source = $derived(sourceOf(decision));
  const table = $derived(
    "table" in decision ? project.tables.find((table) => table.id === decision.table) : undefined,
  );

  /** The file that a decision is about. */
  function sourceOf(decision: DecisionView): ProjectView["sources"][number] | undefined {
    if (decision.type === "file") return project.sources.find((source) => source.id === decision.source);
    if (!("area" in decision)) return undefined;
    return project.sources.find((source) => source.areas.some((area) => area.id === decision.area));
  }

  const text = $derived.by(() => {
    const file = source?.name ?? "";
    const name = table?.name ?? "";
    switch (decision.type) {
      case "questions":
        return t.run.questions(decision.count);
      case "file":
        return `${t.run.file(file)} ${problemText(t, decision.problem)}`;
      case "noTable":
        return t.run.noTable(file);
      case "noColumns":
        return t.run.noColumns(file, t.common.list(decision.columns));
      case "fewRows":
        return t.run.fewRows(file, decision.now, decision.before);
      case "misfits":
        return t.run.misfits(name, decision.rows);
      case "key":
        return t.run.repeatedRows(decision.rows, name);
      case "destination":
        return decision.changed ? t.run.changedDatabase(database) : t.run.otherDatabase(database);
    }
  });

  function seeFile(): void {
    if (source === undefined) return;
    place.file = { type: "source", id: source.id };
    place.tab = "files";
  }

  /** Shows the values that a step cannot read. */
  function seeRows(step: string): void {
    if (table === undefined) return;
    const column = table.steps.find((one) => one.id === step)?.columns[0];
    place.open(table.id);
    if (column !== undefined) place.view = { type: "cells", column, kind: "doesNotFit" };
  }

  function chooseFile(): void {
    const id = source?.id;
    if (id === undefined) return;
    void workbench.attempt.run(async () => {
      const [path] = await (await system).chooseFiles();
      if (path !== undefined) await workbench.ask("place_source", { source: id, path });
    });
  }
</script>

<section class="flex max-w-[68ch] flex-col items-start gap-2 border-l-2 border-problem pl-3">
  <p role="status">{text}</p>
  <div class="flex flex-wrap gap-1">
    {#if decision.type === "file"}
      <Button disabled={busy} onclick={() => onsave(false)}>{t.common.retry}</Button>
      <Button disabled={busy} onclick={chooseFile}>{t.files.choosePlace}</Button>
    {:else if decision.type === "noTable" || decision.type === "noColumns"}
      <Button onclick={seeFile}>{t.run.seeFile}</Button>
    {:else if decision.type === "fewRows"}
      <Button disabled={busy} onclick={() => onsave(true)}>{t.run.saveAnyway}</Button>
      <Button onclick={seeFile}>{t.run.seeFile}</Button>
    {:else if decision.type === "misfits"}
      {const step = $derived(decision.step)}
      <Button onclick={() => seeRows(step)}>{t.run.seeRows}</Button>
    {:else if decision.type === "key"}
      {const id = $derived(decision.table)}
      <Button disabled={busy} onclick={() => onnumber(id)}>{t.run.useNumber}</Button>
    {:else if decision.type === "destination"}
      <Button kind="danger" disabled={busy} onclick={() => onsave(true)}>{t.run.replace}</Button>
      <Button disabled={busy} onclick={onplace}>{t.run.otherPlace}</Button>
    {:else}
      <Button onclick={() => place.openQuestion()}>{t.run.answer}</Button>
    {/if}
  </div>
</section>
