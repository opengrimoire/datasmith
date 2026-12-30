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
    ConditionInput,
    OpenedCell,
    ProjectView,
    RepairInput,
    TablePageInput,
    TableView,
    TrialView,
    View,
  } from "../../lib/api/generated/commands.ts";
  import { conditionOf } from "../../lib/project/condition.ts";
  import type { StepForm } from "../../lib/project/form.svelte.ts";
  import { hasOwnNames } from "../../lib/project/format.ts";
  import { type Addition, additionsOf, columnsOf, startInput, withPicked } from "../../lib/project/input.ts";
  import { type LookupInput, onlyOne, readable } from "../../lib/project/lookup.ts";
  import type { Place as Where } from "../../lib/project/place.svelte.ts";
  import { withoutPartnerText } from "../../lib/project/relations.ts";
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
  import StepList from "./StepList.svelte";
  import StepPanel from "./StepPanel.svelte";
  import TableTrouble from "./TableTrouble.svelte";
  import Unite from "./Unite.svelte";

  const { project, table, place }: { project: ProjectView; table: TableView; place: Where } = $props();

  /** Letters that a column of an earlier step has at least. */
  const EARLIER = 18;
  /** Letters of a cell that a page has at most. It is the limit in Rust. */
  const MOST_LETTERS = 300;

  const t = $derived(preferences.t);
  const form = $derived(place.form);
  /** The step that the person writes, with what it does. */
  const trial = $derived(form === null || givesNoRows(form.shown, project.trial) ? null : form.shown);
  const view = $derived<View>(
    trial === null
      ? place.view
      : { type: "trial", number: trial.number, touched: form?.onlyTouched === true },
  );
  /** A step that makes other rows has none until it works. The person sees the rows before it, and not an empty table. */
  function givesNoRows(shown: StepForm["shown"], trial: TrialView | null): boolean {
    const code = trial?.number === shown?.number ? trial?.problem?.code : undefined;
    return code === "several" || code === "result_too_large";
  }

  /** Each change of a step is another trial, but the person looks at the same rows. */
  const viewKey = $derived(
    JSON.stringify([table.id, view.type === "trial" ? { ...view, number: null } : view]),
  );
  /** The rows of an earlier step can have other columns than the end of the table. */
  const isEarlier = $derived(view.type === "after" || view.type === "taken" || view.type === "alone");
  /** The tables where a step of this one can look. */
  const others = $derived(readable(table, project.tables));
  const isEnd = $derived(!isEarlier && view.type !== "trial");
  const revision = $derived(project.status.revision);
  const changes = $derived(project.status.changes);

  const earlier = new Latest<{ key: string; heads: ColumnHead[] }>();
  $effect(() => {
    dependOn(revision);
    askEarlier();
  });

  function askEarlier(): void {
    if (!isEarlier) return;
    const [key, input] = [viewKey, { table: table.id, view }];
    void earlier.ask(async () => ({ key, heads: await call("columns", input) }));
  }

  /** The columns of the view, or `null` until they are known. */
  const heads = $derived.by<readonly ColumnHead[] | null>(() => {
    if (trial !== null) return trial.heads;
    if (!isEarlier) return table.columns.map(({ id, name, kind }) => ({ id, name, kind, change: null }));
    return earlier.value?.key === viewKey ? earlier.value.heads : null;
  });
  const columns = $derived(heads?.map(column) ?? []);
  const files = $derived(
    table.areas.map((area) => {
      const source = project.sources.find((source) => source.areas.some((one) => one.id === area));
      return { name: source?.name ?? "", above: source !== undefined && hasOwnNames(source.format) ? 1 : 0 };
    }),
  );

  function column(head: ColumnHead): TableColumn {
    const known = table.columns.find((one) => one.id === head.id);
    return {
      id: head.id,
      name: head.name,
      kind: head.kind,
      change: head.change,
      width: place.widths.get(head.id) ?? widthOf(head, longestOf(known?.longest ?? null)),
      strip: isEnd ? (known?.strip ?? null) : null,
      asks: known !== undefined && known.asks.length > 0,
    };
  }

  /**
   * The longest value is known only for the end of the table. An earlier text, such as a total, can be longer. A new
   * step sees almost the same rows as the end, so the columns keep their width.
   */
  function longestOf(longest: number | null): number | null {
    const isEarlier = !isEnd && form?.step !== null;
    return isEarlier && longest !== null ? Math.max(longest, EARLIER) : longest;
  }

  /** Another table, view or list of columns starts with no cells. */
  const cellsKey = $derived(heads === null ? null : `${viewKey} ${heads.map((head) => head.id).join(" ")}`);
  const cells = $derived.by(() => {
    if (cellsKey === null) return null;
    const [id, shown] = untrack(() => [table.id, view]);
    return new Cells((block) => call("table_page", request(id, present(shown), block)));
  });

  /** The same rows of the trial that is on the screen now. */
  function present(shown: View): View {
    return shown.type === "trial" && trial !== null ? { ...shown, number: trial.number } : shown;
  }

  function request(id: string, shown: TablePageInput["view"], block: Block): TablePageInput {
    return { revision: workbench.revision, table: id, view: shown, ...block };
  }

  $effect(() => {
    const shown = cells;
    return () => shown?.close();
  });
  $effect(() => {
    dependOn(revision);
    dependOn(trial?.number);
    cells?.renew();
  });
  $effect(() => {
    dependOn(changes);
    cells?.retry();
  });

  /** What the table shows when it does not show all rows. */
  const title = $derived.by(() => {
    if (view.type === "all" || view.type === "trial") return null;
    if (view.type === "cells") {
      const name = table.columns.find((one) => one.id === view.column)?.name ?? "";
      return t.clean.of(name, view.kind);
    }
    if (view.type === "after") return t.clean.until(stepOf(view.step));
    if (view.type === "alone") return t.lookup.aloneIn(stepOf(view.step));
    if (view.type === "sameKey") return t.clean.sameKey;
    const by = view.by;
    if (by.type === "reading") return t.steps.byReading[by.choice];
    if (by.type === "step") return stepOf(by.step);
    if (by.type === "tie") return t.steps.ties;
    if (by.type === "noKey") return t.steps.noKey;
    if (by.type === "noPartner") return withoutPartnerText(t, by.relation, table, project.tables);
    return t.steps.required(table.columns.find((one) => one.id === by.column)?.name ?? "");
  });

  function stepOf(id: string): string {
    const step = table.steps.find((one) => one.id === id);
    return step === undefined ? "" : stepText(t, step, { columns: table.columns, marks: preferences.marks });
  }

  let menu = $state.raw<{ place: Place; anchor: Anchor } | null>(null);
  let header = $state.raw<{ column: string; anchor: Anchor } | null>(null);
  /** The columns that a new step is about, while the person chooses what it does. */
  let adds = $state.raw<{ columns: readonly string[]; anchor: Anchor } | null>(null);
  /** The cell that a person changes. It stays the same one, whatever the table shows after that. */
  interface Edited {
    anchor: Anchor;
    revision: number;
    table: string;
    view: View;
    row: number;
    column: ColumnHead;
  }
  let edited = $state.raw<Edited | null>(null);
  let selected = $state.raw<Range | null>(null);

  /** Copies cells as a spreadsheet does. The clipboard takes a promise, because the click must not get old. */
  function copy(range: Range, names: boolean): void {
    const block = {
      row: range.from.row,
      rows: range.to.row - range.from.row + 1,
      column: range.from.column,
      columns: range.to.column - range.from.column + 1,
    };
    void workbench.beside(async () => {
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
  const canEdit = $derived(view.type !== "after" && view.type !== "trial");

  function add(kind: Addition, columns: readonly string[]): void {
    if (kind === "unite") {
      place.unite(table.id);
      return;
    }
    const known = columns.filter((column) => table.columns.some((one) => one.id === column));
    const input = startInput(t, kind, known, table.columns, others, preferences.shownLanguage);
    place.write(table.id, null, input, kind);
  }

  /** A condition that only the rows with the same value fit, or `null` for a cell that has no clear one. */
  function sameAs(at: Place): ConditionInput | null {
    const column = heads?.[at.column];
    const cell = cells?.at(at.row, at.column);
    if (form !== null || !isEnd || column === undefined || cell === undefined) return null;
    if (cell.state === "blank" || cell.state === "emptied") return conditionOf(column.id, "empty");
    // A page has only the start of a long text.
    if (cell.state !== "value" || cell.text === null || cell.text.length >= MOST_LETTERS) return null;
    return conditionOf(column.id, "oneOf", [cell.text]);
  }

  function filterBy(condition: ConditionInput | null, keep: boolean): void {
    if (condition === null) return;
    place.write(table.id, null, { type: "filter", keep, any: false, conditions: [condition] });
  }

  /** Opens a column. While a person writes a step, a column goes into the step instead. */
  function open(column: string): void {
    if (form === null) place.column = column;
    else if (form.columns?.some((head) => head.id === column) === false) return;
    else if (form.insert !== null) form.insert(column);
    else {
      form.change(withPicked(t, form.input, column, form.columns ?? table.columns, others, form.kind));
    }
  }

  function columnsIn(range: Range): string[] {
    return columns.slice(range.from.column, range.to.column + 1).map((column) => column.id);
  }

  function edit(at: Place, anchor: Anchor): void {
    const column = heads?.[at.column];
    if (!canEdit || column === undefined) return;
    edited = { anchor, revision, table: table.id, view, row: at.row, column };
  }

  /** Asks something about the cell. After a problem, the next try is about the present project. */
  async function about<Answer>(cell: Edited, question: () => Promise<Answer>): Promise<Answer> {
    try {
      return await question();
    } catch (error) {
      await workbench.look();
      if (edited === cell) edited = { ...cell, revision: workbench.revision };
      throw error;
    }
  }

  function openCell(cell: Edited): Promise<OpenedCell> {
    const { revision, table, view, row, column } = cell;
    return about(cell, () => call("cell", { revision, table, view, row, column: column.id }));
  }

  /** Changes a cell. Rust refuses it when the cell has another value than the one that was opened. */
  function saveCell(cell: Edited, repair: Pick<RepairInput, "from" | "stored" | "to">): Promise<void> {
    const { revision, table, view, row, column } = cell;
    return about(cell, () => workbench.repair({ revision, table, view, row, column: column.id, ...repair }));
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
      <TableTrouble problem={table.problem} {project} {place} />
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
          chosen={form === null ? place.about : columnsOf(form.input, form.columns ?? table.columns)}
          empty={view.type === "all" ? t.clean.noRows : t.clean.empty}
          onopen={open}
          onheader={(column: string, anchor: Anchor) => {
            if (form === null) header = { column, anchor };
          }}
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
        <div class="px-4"><Trouble problem={earlier.problem} onretry={askEarlier} /></div>
      {/if}
    </div>
    {#if form !== null}
      {#key form}
        <StepPanel
          {form}
          {table}
          {others}
          onclose={() => place.closeForm()}
          onrepeated={(input: LookupInput) => place.write(input.table, null, onlyOne(input))}
        />
      {/key}
    {:else if place.unites}
      {#key table.id}
        <Unite {project} {table} onclose={() => place.closeForm()} />
      {/key}
    {:else if place.column !== null}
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
  {const same = $derived(sameAs(at))}
  <Menu
    label={t.common.more}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      { label: t.clean.edit, keys: "F2", disabled: !canEdit, act: () => edit(at, anchor) },
      {
        label: t.clean.openColumn,
        keys: "Enter",
        disabled: form !== null,
        act: () => (place.column = columns[at.column]?.id ?? null),
      },
      {
        label: t.forms.add,
        disabled: form !== null,
        act: () => (adds = { columns: columnsIn(range), anchor }),
      },
      {
        label: same?.type === "empty" ? t.clean.keepMissing : t.clean.keepValue,
        apart: true,
        disabled: same === null,
        act: () => filterBy(same, true),
      },
      {
        label: same?.type === "empty" ? t.clean.removeMissing : t.clean.removeValue,
        disabled: same === null,
        act: () => filterBy(same, false),
      },
      { label: t.clean.copy, keys: "Ctrl+C", apart: true, act: () => copy(range, false) },
      { label: t.clean.copyWithNames, act: () => copy(range, true) },
    ]}
  />
{/if}

{#if header !== null}
  {const { column, anchor } = $derived(header)}
  <Menu
    label={t.common.more}
    {anchor}
    onclose={() => (header = null)}
    actions={[
      { label: t.clean.openColumn, act: () => (place.column = column) },
      { label: t.forms.add, act: () => (adds = { columns: [column], anchor }) },
      { label: t.clean.removeColumn, apart: true, act: () => add("remove", [column]) },
    ]}
  />
{/if}

{#if adds !== null}
  {const { columns, anchor } = $derived(adds)}
  <StepList
    {anchor}
    kinds={additionsOf(table, project.tables)}
    onchoose={(kind: Addition) => add(kind, columns)}
    onclose={() => (adds = null)}
  />
{/if}

{#if edited !== null}
  {const cell = $derived(edited)}
  <CellEditor
    anchor={cell.anchor}
    table={cell.table}
    column={cell.column}
    open={() => openCell(cell)}
    onsave={(repair: Pick<RepairInput, "from" | "stored" | "to">) => saveCell(cell, repair)}
    onclose={() => (edited = null)}
  />
{/if}
