<!--
  @component
  A table of the project with everything that its steps do, and the details of one column.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { call } from "../../lib/api/client.ts";
  import type {
    CellKind,
    ColumnHead,
    ProjectView,
    TablePageInput,
    TableView,
  } from "../../lib/api/generated/commands.ts";
  import type { Place as Where } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Table from "../../lib/table/Table.svelte";
  import { type Block, Cells } from "../../lib/table/cells.svelte.ts";
  import { type TableColumn, widthOf } from "../../lib/table/columns.ts";
  import type { Place, Range } from "../../lib/table/select.ts";
  import { stepText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import Menu from "../../lib/ui/Menu.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import type { Anchor } from "../../lib/ui/floating.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import CellEditor from "./CellEditor.svelte";
  import ColumnPanel from "./ColumnPanel.svelte";

  const { project, table, place }: { project: ProjectView; table: TableView; place: Where } = $props();

  /** Letters that a column of an earlier step has at least. */
  const EARLIER = 18;

  const t = $derived(preferences.t);
  const view = $derived(place.view);
  const viewKey = $derived(JSON.stringify([table.id, view]));
  /** The rows of an earlier step can have other columns than the end of the table. */
  const isEarlier = $derived(view.type === "after" || view.type === "taken");
  const revision = $derived(project.status.revision);
  const changes = $derived(project.status.changes);

  const earlier = new Latest<{ key: string; heads: ColumnHead[] }>();
  $effect(() => {
    dependOn(revision);
    if (!isEarlier) return;
    const [key, input] = [viewKey, { table: table.id, view }];
    void earlier.ask(async () => ({ key, heads: await call("columns", input) }));
  });

  /** The columns of the view, or `null` until they are known. */
  const heads = $derived<readonly ColumnHead[] | null>(
    !isEarlier ? table.columns : earlier.value?.key === viewKey ? earlier.value.heads : null,
  );
  const columns = $derived(heads?.map(column) ?? []);
  const files = $derived(
    table.areas.map(
      (area) => project.sources.find((source) => source.areas.some((one) => one.id === area))?.name ?? "",
    ),
  );

  function column(head: ColumnHead): TableColumn {
    const known = table.columns.find((one) => one.id === head.id);
    return {
      id: head.id,
      name: head.name,
      kind: head.kind,
      width: place.widths.get(head.id) ?? widthOf(head, longestOf(known?.longest ?? null)),
      strip: isEarlier ? null : (known?.strip ?? null),
      asks: known !== undefined && known.asks.length > 0,
    };
  }

  /** The longest value is known only for the end of the table. An earlier text, such as a total, can be longer. */
  function longestOf(longest: number | null): number | null {
    return isEarlier && longest !== null ? Math.max(longest, EARLIER) : longest;
  }

  /** Another table, view or list of columns starts with no cells. */
  const cellsKey = $derived(heads === null ? null : `${viewKey} ${heads.map((head) => head.id).join(" ")}`);
  const cells = $derived.by(() => {
    if (cellsKey === null) return null;
    const [id, shown] = untrack(() => [table.id, view]);
    return new Cells((block) => call("table_page", request(id, shown, block)));
  });

  function request(id: string, shown: TablePageInput["view"], block: Block): TablePageInput {
    return { revision: workbench.revision, table: id, view: shown, ...block };
  }

  $effect(() => {
    const shown = cells;
    return () => shown?.close();
  });
  $effect(() => {
    dependOn(revision);
    cells?.renew();
  });
  $effect(() => {
    dependOn(changes);
    cells?.retry();
  });

  /** What the table shows when it does not show all rows. */
  const title = $derived.by(() => {
    if (view.type === "all") return null;
    if (view.type === "cells") {
      const name = table.columns.find((one) => one.id === view.column)?.name ?? "";
      return t.clean.of(name, view.kind);
    }
    if (view.type === "after") return t.clean.until(stepOf(view.step));
    const by = view.by;
    if (by.type === "reading") return t.steps.byReading[by.choice];
    if (by.type === "step") return stepOf(by.step);
    return t.steps.required(table.columns.find((one) => one.id === by.column)?.name ?? "");
  });

  function stepOf(id: string): string {
    const step = table.steps.find((one) => one.id === id);
    return step === undefined ? "" : stepText(t, step);
  }

  let menu = $state.raw<{ place: Place; anchor: Anchor } | null>(null);
  let edited = $state.raw<{ place: Place; anchor: Anchor; revision: number } | null>(null);
  let selected = $state.raw<Range | null>(null);

  /** Copies cells as a spreadsheet does. The clipboard takes a promise, because the click must not get old. */
  function copy(range: Range, names: boolean): void {
    const block = {
      row: range.from.row,
      rows: range.to.row - range.from.row + 1,
      column: range.from.column,
      columns: range.to.column - range.from.column + 1,
    };
    void workbench.attempt.run(async () => {
      const text = call("copy_cells", { cells: request(table.id, view, block), names });
      const item = new ClipboardItem({
        "text/plain": text.then((text) => new Blob([text], { type: "text/plain" })),
      });
      const [, written] = await Promise.allSettled([text, navigator.clipboard.write([item])]);
      await text;
      if (written.status === "rejected") throw written.reason;
    });
  }

  /** An earlier step shows values before the later ones, so a change there would not be what the person sees. */
  const canEdit = $derived(view.type !== "after");

  function edit(at: Place, anchor: Anchor): void {
    if (canEdit) edited = { place: at, anchor, revision };
  }

  function filter(column: string, kind: CellKind): void {
    place.view = { type: "cells", column, kind };
  }
</script>

<div class="flex h-full min-h-0 flex-col">
  {#if project.tables.length > 1}
    <div class="flex shrink-0 flex-wrap gap-x-5 border-b border-rule px-4">
      {#each project.tables as one (one.id)}
        <button
          type="button"
          aria-current={one.id === table.id ? "true" : undefined}
          onclick={() => place.open(one.id)}
          class={[
            "-mb-px h-9 max-w-48 truncate border-b-2",
            one.id === table.id
              ? "border-accent font-semibold"
              : "border-transparent text-text-2 hover:text-text",
          ]}
        >
          {one.name}
        </button>
      {/each}
    </div>
  {/if}
  {#if title !== null}
    <div class="flex min-h-9 shrink-0 items-center gap-2 border-b border-rule px-4">
      <p class="min-w-0 truncate">{title}</p>
      <Button kind="quiet" onclick={() => (place.view = { type: "all" })}>{t.clean.allRows}</Button>
    </div>
  {/if}
  {#if table.problem !== null}
    <div class="shrink-0 border-b border-rule px-4">
      <Trouble problem={table.problem} onretry={() => void workbench.act("prepare", {})} />
    </div>
  {/if}

  <div class="@container/work relative flex min-h-0 flex-1">
    <div class="min-w-0 flex-1">
      {#if cells !== null}
        <Table
          label={title === null ? table.name : `${table.name}: ${title}`}
          {cells}
          subject={viewKey}
          lines={table.count?.read ?? cells.total ?? 0}
          {columns}
          {files}
          open={place.column}
          empty={view.type === "all" ? t.clean.noRows : t.clean.empty}
          onopen={(column: string) => (place.column = column)}
          onfilter={filter}
          onwidth={(column: string, width: number) => place.widths.set(column, width)}
          oncopy={(range: Range) => copy(range, false)}
          onedit={edit}
          onmenu={(at: Place, anchor: Anchor, range: Range) => {
            selected = range;
            menu = { place: at, anchor };
          }}
        />
      {:else if earlier.problem !== null}
        <div class="px-4"><Trouble problem={earlier.problem} /></div>
      {/if}
    </div>
    {#if place.column !== null}
      {#key `${table.id} ${place.column}`}
        <ColumnPanel
          {table}
          column={place.column}
          {changes}
          onfilter={filter}
          onclose={() => (place.column = null)}
        />
      {/key}
    {/if}
  </div>
</div>

{#if menu !== null}
  {const { place: at, anchor } = $derived(menu)}
  {const range = $derived(selected ?? { from: at, to: at })}
  <Menu
    label={t.common.more}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      { label: t.clean.edit, keys: "F2", disabled: !canEdit, act: () => edit(at, anchor) },
      {
        label: t.clean.openColumn,
        keys: "Enter",
        act: () => (place.column = columns[at.column]?.id ?? null),
      },
      { label: t.clean.copy, keys: "Ctrl+C", apart: true, act: () => copy(range, false) },
      { label: t.clean.copyWithNames, act: () => copy(range, true) },
    ]}
  />
{/if}

{#if edited !== null && cells !== null}
  {const { place: at, anchor, revision: seen } = $derived(edited)}
  {const head = $derived(columns[at.column])}
  {const cell = $derived(cells.at(at.row, at.column))}
  {#if head !== undefined && cell !== undefined && seen === revision}
    <CellEditor
      {anchor}
      column={head}
      {cell}
      table={table.id}
      read={() =>
        call("copy_cells", {
          cells: request(table.id, view, { row: at.row, rows: 1, column: at.column, columns: 1 }),
          names: false,
        })}
      onsave={(to: string | null) =>
        void workbench.repair({ table: table.id, view, row: at.row, column: head.id, to })}
      onclose={() => (edited = null)}
    />
  {/if}
{/if}
