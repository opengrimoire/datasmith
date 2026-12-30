<!--
  @component
  The tables as lists of columns, side by side. Lines connect the chosen table with the ones that belong to it.
-->
<script lang="ts">
  import Key from "@lucide/svelte/icons/key-round";
  import type { ColumnView, TableKeyView, TableView } from "../../lib/api/generated/commands.ts";
  import { type Box, columnsOfKey, linePath, shownColumns } from "../../lib/project/structure.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { dependOn } from "../../lib/ui/depend.ts";

  interface Props {
    tables: readonly TableView[];
    keys: readonly TableKeyView[];
    /** The table that the person looks at. */
    chosen: string | null;
    onchoose: (table: string) => void;
    oncolumn: (table: string, column: string) => void;
  }

  const { tables, keys, chosen, onchoose, oncolumn }: Props = $props();

  const t = $derived(preferences.t);
  let space = $state<HTMLElement>();
  let paths = $state.raw<string[]>([]);
  /** Tables whose columns are all visible. */
  let whole = $state.raw<readonly string[]>([]);

  /** Both ends of each relation of the chosen table. */
  const ends = $derived(
    tables.flatMap((table) =>
      table.relations
        .filter((relation) => !relation.broken && (table.id === chosen || relation.to === chosen))
        .flatMap((relation) =>
          relation.columns.flatMap((column, place) => {
            const other = columnsOfKey(keyOf(relation.to)?.key)[place];
            return other === undefined ? [] : [{ from: [table.id, column], to: [relation.to, other] }];
          }),
        ),
    ),
  );

  function keyOf(table: string): TableKeyView | undefined {
    return keys.find((key) => key.table === table);
  }

  /** What a column has. One without a decision is saved as a text. */
  function kindOf({ kind }: ColumnView): string {
    return t.kinds[kind.type === "raw" ? "text" : kind.type];
  }

  /** The name of the table that a column refers to. */
  function goal(table: TableView, column: string): string | null {
    const relation = table.relations.find((one) => !one.broken && one.columns.includes(column));
    return tables.find((other) => other.id === relation?.to)?.name ?? null;
  }

  function boxOf([table = "", column = ""]: readonly string[]): Box | null {
    const row = space?.querySelector(`[data-table="${table}"] [data-column="${column}"]`);
    if (space === undefined || row === null || row === undefined) return null;
    const outer = space.getBoundingClientRect();
    const inner = row.getBoundingClientRect();
    return {
      left: inner.left - outer.left,
      right: inner.right - outer.left,
      middle: (inner.top + inner.bottom) / 2 - outer.top,
    };
  }

  function measure(): void {
    paths = ends.flatMap(({ from, to }) => {
      const [start, end] = [boxOf(from), boxOf(to)];
      return start === null || end === null ? [] : [linePath(start, end)];
    });
  }

  $effect(() => {
    dependOn(tables);
    dependOn(whole);
    measure();
  });
  $effect(() => {
    if (space === undefined) return;
    const observer = new ResizeObserver(measure);
    observer.observe(space);
    return () => observer.disconnect();
  });
</script>

<div bind:this={space} class="relative">
  <svg class="pointer-events-none absolute inset-0 size-full overflow-visible" aria-hidden="true">
    {#each paths as path (path)}
      <path d={path} class="fill-none stroke-accent" stroke-width="1.5" />
    {/each}
  </svg>
  <ul class="flex flex-wrap items-start gap-x-12 gap-y-7">
    {#each tables as table (table.id)}
      {const key = $derived(keyOf(table.id)?.key ?? null)}
      {const shown = $derived(whole.includes(table.id) ? table.columns : shownColumns(table, key))}
      <li
        data-table={table.id}
        class={[
          "relative w-64 min-w-0 rounded-md border bg-surface",
          table.id === chosen ? "border-accent" : "border-rule-strong",
        ]}
      >
        <h3 class="border-b border-rule">
          <button
            type="button"
            title={t.database.details(table.name)}
            aria-current={table.id === chosen ? "true" : undefined}
            onclick={() => onchoose(table.id)}
            class="block w-full truncate rounded-t px-3 py-1.5 text-left font-semibold hover:bg-hover"
          >
            {table.name}
          </button>
        </h3>
        <ul class="py-1">
          {#if key?.type === "generated"}
            <li class="flex min-h-7 items-center gap-2 px-3">
              <Key
                size="0.875rem"
                strokeWidth={1.75}
                class="shrink-0 text-text-2"
                aria-label={t.database.isKey}
              />
              <span class="min-w-0 flex-1 truncate">{key.name ?? t.run.numberName}</span>
              <span class="shrink-0 text-[0.78125rem] text-text-3">{t.database.newNumber}</span>
            </li>
          {/if}
          {#each shown as column (column.id)}
            {const to = $derived(goal(table, column.id))}
            <li data-column={column.id}>
              <button
                type="button"
                title={column.name}
                onclick={() => oncolumn(table.id, column.id)}
                class="flex min-h-7 w-full items-center gap-2 px-3 text-left hover:bg-hover"
              >
                {#if columnsOfKey(key).includes(column.id)}
                  <Key
                    size="0.875rem"
                    strokeWidth={1.75}
                    class="shrink-0 text-text-2"
                    aria-label={t.database.isKey}
                  />
                {/if}
                <span class="min-w-0 flex-1 truncate">{column.name}</span>
                <span class="max-w-28 shrink-0 truncate text-[0.78125rem] text-text-3">
                  {to === null ? kindOf(column) : t.database.refersTo(to)}
                </span>
              </button>
            </li>
          {/each}
        </ul>
        {#if shown.length < table.columns.length}
          <button
            type="button"
            onclick={() => (whole = [...whole, table.id])}
            class="w-full rounded-b border-t border-rule px-3 py-1.5 text-left text-text-2 hover:bg-hover"
          >
            {t.database.allColumns(table.columns.length)}
          </button>
        {/if}
      </li>
    {/each}
  </ul>
</div>
