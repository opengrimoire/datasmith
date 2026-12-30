<!--
  @component
  The tables that cannot be saved yet: their rows cannot be told apart, or a step stopped.
-->
<script lang="ts">
  import type { ProjectView, TableKeyView, TableView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { type Saving, useNumber } from "../../lib/project/saving.svelte.ts";
  import { columnsOfKey } from "../../lib/project/structure.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import TableTrouble from "../clean/TableTrouble.svelte";
  import { keyColumns } from "./words.ts";

  const { saving, project, place }: { saving: Saving; project: ProjectView; place: Place } = $props();

  const t = $derived(preferences.t);
  const troubles = $derived(
    saving.tables.filter(({ key }) => key.problem !== null || (key.repeated ?? 0) > 0),
  );

  /** Says which rows the key does not tell apart. */
  function repeated(table: TableView, key: TableKeyView): string {
    const columns = key.key === null ? [] : keyColumns(table, key.key);
    return t.run.repeated(key.repeated ?? 0, table.name, t.common.list(columns));
  }

  /** Opens the place where a person chooses other columns. */
  function change(table: string): void {
    place.choose(table);
    place.isDetailed = true;
    place.tab = "database";
  }
</script>

{#if troubles.length > 0}
  <ul class="flex max-w-3xl flex-col gap-4">
    {#each troubles as { table, key } (table.id)}
      <li>
        {#if key.problem !== null}
          <p class="font-semibold wrap-break-word">{table.name}</p>
          <TableTrouble problem={key.problem} {project} {place} />
        {:else}
          <div class="flex flex-col items-start gap-2 border-l-2 border-problem pl-3">
            <p>{repeated(table, key)}</p>
            <div class="flex flex-wrap gap-2">
              <Button onclick={() => useNumber(table.id)}>{t.run.useNumber}</Button>
              <Button onclick={() => change(table.id)}>{t.database.changeKey}</Button>
              <Button kind="quiet" onclick={() => place.showSameKey(table.id, columnsOfKey(key.key))}>
                {t.run.seeRows}
              </Button>
            </div>
          </div>
        {/if}
      </li>
    {/each}
  </ul>
{/if}
