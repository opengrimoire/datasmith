<!--
  @component
  Cells that are not the same in the database and in the files. It shows the first ones, each with what names its row.
-->
<script lang="ts">
  import type { DifferenceView, TableView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { isNumber, show } from "../../lib/table/format.ts";

  interface Props {
    examples: readonly DifferenceView[];
    table: TableView;
  }

  const { examples, table }: Props = $props();
  const t = $derived(preferences.t);

  function columnOf(id: string): TableView["columns"][number] | undefined {
    return table.columns.find((column) => column.id === id);
  }

  function text(id: string, value: string): string {
    const kind = columnOf(id)?.kind;
    return kind === undefined ? value : show(value, kind, preferences.marks, t.values);
  }

  const names = $derived(examples[0]?.key.map(({ column }) => columnOf(column)?.name ?? "") ?? []);
  const rows = $derived(
    examples.map((one) => {
      const kind = columnOf(one.column)?.kind;
      return {
        key: one.key.map(({ column, value }) => text(column, value)),
        column: columnOf(one.column)?.name ?? "",
        values: [one.database, one.files].map((value) => (value === null ? null : text(one.column, value))),
        isNumber: kind !== undefined && isNumber(kind),
      };
    }),
  );
</script>

{#snippet head(name: string)}
  <th class="py-1 pr-5 text-left text-[0.78125rem] leading-4 font-normal text-text-3">{name}</th>
{/snippet}

<table class="my-1 max-w-full table-auto">
  <thead>
    <tr class="border-b border-rule">
      {#each names as name, place (place)}
        {@render head(name)}
      {/each}
      {@render head(t.run.column)}
      {@render head(t.run.databaseValue)}
      {@render head(t.run.filesValue)}
    </tr>
  </thead>
  <tbody class="font-mono text-[0.8125rem] leading-5">
    {#each rows as row, place (place)}
      <tr class="border-b border-rule">
        {#each row.key as value, part (part)}
          <td class="max-w-40 truncate py-1 pr-5" title={value}>{value}</td>
        {/each}
        <td class="max-w-40 truncate py-1 pr-5 font-sans" title={row.column}>{row.column}</td>
        {#each row.values as value, side (side)}
          {#if value === null}
            <td class="py-1 pr-5 font-sans text-text-3">{t.run.empty}</td>
          {:else}
            <td class={["max-w-48 truncate py-1 pr-5", row.isNumber && "tabular-nums"]} title={value}>
              {value}
            </td>
          {/if}
        {/each}
      </tr>
    {/each}
  </tbody>
</table>
