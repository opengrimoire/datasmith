<!--
  @component
  A table of any length. It draws only the visible cells, inside a layer that stays in place while the area scrolls.
  The area has the focus, and the arrows move a cell inside of it, as in a spreadsheet.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import type { CellKind } from "../api/generated/commands.ts";
  import { preferences } from "../settings/preferences.svelte.ts";
  import Trouble from "../ui/Trouble.svelte";
  import { dependOn } from "../ui/depend.ts";
  import { type Anchor, point } from "../ui/floating.ts";
  import { scale } from "../ui/scale.svelte.ts";
  import type { Cells, ReadyCell } from "./cells.svelte.ts";
  import { type TableColumn, type TableFile, gutterWidth, limitWidth } from "./columns.ts";
  import { isNumber, show } from "./format.ts";
  import { areaHeight, clamp, columnEdges, ratio, visibleColumns, visibleRows } from "./scroll.ts";
  import { type Place, type Range, contains, moveInTable, rangeOf, reveal } from "./select.ts";

  interface Props {
    /** What the table has, for a person who cannot see it. */
    label: string;
    cells: Cells;
    /** Which rows these are. Other rows start at the first one. */
    subject: string;
    /** About how many lines the largest file has. The line numbers get enough space for it. */
    lines: number;
    columns: readonly TableColumn[];
    /** The files, by their place in the table. */
    files: readonly TableFile[];
    /** The column whose details are open. The table shows where it is. */
    open: string | null;
    /** The columns that the person works on. */
    chosen: readonly string[];
    /** What stands there when there are no rows. */
    empty: string;
    onopen: (column: string) => void;
    /** The person wants to see what is possible with a column. */
    onheader: (column: string, anchor: Anchor) => void;
    /** Shows only the rows with this kind of cell. */
    onfilter: (column: string, kind: CellKind) => void;
    onwidth: (column: string, width: number) => void;
    oncopy: (range: Range) => void;
    /** The person wants to change a cell. */
    onedit: (place: Place, anchor: Anchor) => void;
    /** The person wants to see what is possible with a cell. */
    onmenu: (place: Place, anchor: Anchor, range: Range) => void;
  }

  const {
    label,
    cells,
    subject,
    lines,
    columns,
    files,
    open,
    chosen,
    empty,
    onopen,
    onheader,
    onfilter,
    onwidth,
    oncopy,
    onedit,
    onmenu,
  }: Props = $props();

  /** Sizes in pixels. They are whole, so that every line has the same width. */
  const ROW = $derived(Math.round(28 * scale.value));
  const STRIP = $derived(Math.round(8 * scale.value));
  const GUTTER = $derived(Math.round(gutterWidth(lines) * scale.value));
  /** Rows that are ready above and below the visible ones. */
  const EXTRA = 8;
  /** How long the old rows stay when the new ones are not here yet, in milliseconds. */
  const HOLD = 100;

  const id = $props.id();
  const t = $derived(preferences.t);
  const rows = $derived(cells.total ?? 0);
  const edges = $derived(columnEdges(columns.map((column) => Math.round(column.width * scale.value))));
  const width = $derived((edges.at(-1) ?? 0) + GUTTER);
  const head = $derived(columns.some((column) => column.strip !== null) ? ROW + STRIP : ROW);

  let area = $state<HTMLDivElement>();
  let layer = $state<HTMLDivElement>();
  let viewWidth = $state(0);
  let viewHeight = $state(0);
  /** Where the person wants to look. */
  let wantedTop = $state(0);
  let wantedLeft = $state(0);
  let isLate = $state(false);
  /** Where the selection started, and the cell of the keyboard. */
  let start = $state.raw<Place | null>(null);
  let active = $state.raw<Place | null>(null);

  const extent = $derived({ content: rows * ROW, view: Math.max(0, viewHeight - head) });
  const step = $derived(ratio(extent));
  const goal = $derived({ top: clamp(wantedTop, extent), left: wantedLeft });
  const goalRows = $derived(visibleRows(goal.top, extent.view, ROW, rows, EXTRA));
  const goalColumns = $derived(visibleColumns(edges, goal.left, Math.max(0, viewWidth - GUTTER)));
  const isHere = $derived(cells.has(goalRows, goalColumns));

  // The table moves when the cells of the new place are here. Without this it would draw empty cells first, and then
  // everything again, which takes twice as long and blinks.
  let last = { top: 0, left: 0 };
  const drawnAt = $derived.by(() => {
    if (isHere || isLate) last = goal;
    return last;
  });
  const top = $derived(clamp(drawnAt.top, extent));
  const left = $derived(drawnAt.left);
  const shownRows = $derived(visibleRows(top, extent.view, ROW, rows, EXTRA));
  const shownColumns = $derived(visibleColumns(edges, left, Math.max(0, viewWidth - GUTTER)));
  const rowList = $derived(list(shownRows.start, shownRows.end));
  const columnList = $derived(list(shownColumns.start, shownColumns.end));
  const size = $derived({
    rows,
    columns: columns.length,
    page: Math.max(1, Math.floor(extent.view / ROW) - 1),
  });
  const range = $derived(start !== null && active !== null && inside(active) ? rangeOf(start, active) : null);

  /** The number of a row as a person counts it in its file. */
  function numberOf(row: { part: number; line: number }): number {
    return row.line - (files[row.part]?.above ?? 0);
  }

  /** The name of the active cell on the page, when it is not scrolled away. */
  const drawn = $derived.by(() => {
    if (range === null || active === null) return undefined;
    const { row, column } = active;
    const isDrawn =
      row >= shownRows.start &&
      row < shownRows.end &&
      column >= shownColumns.start &&
      column < shownColumns.end;
    return isDrawn ? `${id}-${row}-${column}` : undefined;
  });

  $effect(() => {
    cells.want(goalRows, goalColumns);
  });

  $effect(() => {
    if (isHere) {
      isLate = false;
      return;
    }
    const timer = setTimeout(() => (isLate = true), HOLD);
    return () => {
      clearTimeout(timer);
    };
  });

  $effect(() => {
    dependOn(subject);
    untrack(() => {
      start = null;
      active = null;
      scrollTo(0, goal.left);
    });
  });

  /** The column that the details are about. */
  const openAt = $derived.by(() => {
    const about = open ?? chosen.at(-1);
    return columns.findIndex((column) => column.id === about);
  });

  // The details take a part of the width, and must not hide their own column. Only another column or width moves the
  // table, so new counts do not take the person away from another place.
  $effect(() => {
    const [place, view] = [openAt, viewWidth - GUTTER];
    if (place === -1 || view <= 0) return;
    untrack(() => {
      scrollTo(goal.top, reveal(edges[place] ?? 0, edges[place + 1] ?? 0, goal.left, view));
    });
  });

  /** The width of a column as it is drawn. */
  function widthAt(column: number): number {
    return (edges[column + 1] ?? 0) - (edges[column] ?? 0);
  }

  function list(first: number, end: number): number[] {
    return Array.from({ length: end - first }, (_, index) => first + index);
  }

  /** A decision can remove the row or the column of the selection. */
  function inside({ row, column }: Place): boolean {
    return row < rows && column < columns.length;
  }

  /** The scroll bar moved. Our own moves are ignored, because they already have an exact position. */
  function scrolled(): void {
    if (area === undefined) return;
    wantedLeft = area.scrollLeft;
    if (Math.abs(area.scrollTop - goal.top / step) >= 1) wantedTop = area.scrollTop * step;
  }

  function scrollTo(nextTop: number, nextLeft: number): void {
    if (area === undefined) return;
    wantedTop = clamp(nextTop, extent);
    area.scrollTop = wantedTop / step;
    area.scrollLeft = nextLeft;
  }

  /** In a table above the limit, the wheel moves rows and not the scroll bar. Without this it would jump over rows. */
  function wheel(node: HTMLDivElement): () => void {
    const turn = (event: WheelEvent): void => {
      if (step === 1 || event.ctrlKey || event.deltaY === 0) return;
      event.preventDefault();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? ROW : 1;
      scrollTo(goal.top + event.deltaY * unit, node.scrollLeft + event.deltaX * unit);
    };
    node.addEventListener("wheel", turn, { passive: false });
    return () => {
      node.removeEventListener("wheel", turn);
    };
  }

  /** Moves the keyboard to a cell and shows it. `extend` keeps the start of the selection. */
  function go(place: Place, extend: boolean): void {
    if (!extend || start === null) start = place;
    active = place;
    scrollTo(
      reveal(place.row * ROW, (place.row + 1) * ROW, goal.top, extent.view),
      reveal(edges[place.column] ?? 0, edges[place.column + 1] ?? 0, goal.left, viewWidth - GUTTER),
    );
  }

  /** The place of a cell in the window, for something that stands next to it. */
  function anchorOf({ row, column }: Place): Anchor {
    const box = layer?.getBoundingClientRect();
    const x = (box?.left ?? 0) + GUTTER + (edges[column] ?? 0) - left;
    const y = (box?.top ?? 0) + head + (row + 1) * ROW - top;
    return point(Math.max(x, (box?.left ?? 0) + GUTTER), y);
  }

  function pressed(event: KeyboardEvent): void {
    if (event.altKey) return;
    const all = event.ctrlKey || event.metaKey;
    const place = active !== null && inside(active) ? active : null;
    if (all && event.key.toLowerCase() === "a" && rows > 0) {
      start = { row: 0, column: 0 };
      active = { row: rows - 1, column: columns.length - 1 };
    } else if (all && event.key.toLowerCase() === "c" && range !== null) {
      oncopy(range);
    } else if (event.key === "Enter" && !all && place !== null) {
      const column = columns[place.column];
      if (column !== undefined) onopen(column.id);
    } else if (event.key === "F2" && place !== null) {
      onedit(place, anchorOf(place));
    } else if (place !== null && (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey))) {
      onmenu(place, anchorOf(place), range ?? rangeOf(place, place));
    } else {
      const next = moveInTable(event.key, all, place ?? { row: 0, column: 0 }, size);
      if (next === null) return;
      go(place === null ? { row: 0, column: 0 } : next, event.shiftKey);
    }
    event.preventDefault();
  }

  /** The cell at a point of the window. A point outside gives the nearest cell. */
  function cellAt(event: PointerEvent | MouseEvent): Place | null {
    if (layer === undefined || rows === 0 || columns.length === 0) return null;
    const box = layer.getBoundingClientRect();
    const x = event.clientX - box.left - GUTTER + left;
    const y = event.clientY - box.top - head + top;
    const beyond = edges.findIndex((edge) => edge > x);
    return {
      row: Math.min(Math.max(Math.floor(y / ROW), 0), rows - 1),
      column: beyond === -1 ? columns.length - 1 : Math.max(beyond - 1, 0),
    };
  }

  /** A click gives the focus to a cell or a header, which disappears when the table scrolls. The area keeps it. */
  function keepFocus(): void {
    area?.focus({ preventScroll: true });
  }

  function isOnCells(event: MouseEvent): boolean {
    const target = event.target;
    return target instanceof Element && target.closest("[role=gridcell], [role=rowheader]") !== null;
  }

  function pointerDown(event: PointerEvent): void {
    const place = cellAt(event);
    if (place === null || !isOnCells(event)) return;
    const isLine = event.target instanceof Element && event.target.closest("[role=rowheader]") !== null;
    if (event.button !== 0) {
      if (range === null || !contains(range, place.row, place.column)) go(place, false);
      return;
    }
    if (isLine) {
      go({ ...place, column: 0 }, false);
      active = { ...place, column: columns.length - 1 };
      return;
    }
    go(place, event.shiftKey);
    layer?.setPointerCapture(event.pointerId);
  }

  function pointerMove(event: PointerEvent): void {
    if (layer?.hasPointerCapture(event.pointerId) !== true) return;
    const place = cellAt(event);
    if (place !== null && (place.row !== active?.row || place.column !== active.column)) go(place, true);
  }

  /** Changes the width of a column while the pointer moves. */
  function resize(event: PointerEvent, column: TableColumn): void {
    const handle = event.currentTarget;
    if (!(handle instanceof HTMLElement)) return;
    event.preventDefault();
    event.stopPropagation();
    handle.setPointerCapture(event.pointerId);
    const from = event.clientX;
    const before = column.width;
    const move = (next: PointerEvent): void => {
      onwidth(column.id, limitWidth(before + (next.clientX - from) / scale.value));
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener(
      "lostpointercapture",
      () => {
        handle.removeEventListener("pointermove", move);
      },
      { once: true },
    );
  }

  /** A line break would hide the rest of the text. */
  function oneLine(text: string): string {
    return text.replace(/\r\n|\r|\n/g, " \u21b5 ");
  }

  function textOf(cell: Pick<ReadyCell, "text" | "state"> | undefined, column: TableColumn): string {
    if (cell === undefined) return "";
    if (cell.text === null) return "\u2013";
    return oneLine(
      cell.state === "value" ? show(cell.text, column.kind, preferences.marks, t.values) : cell.text,
    );
  }

  /** The parts of a strip, in the order in which they stand. */
  function parts(column: TableColumn): { kind: CellKind; rows: number; look: string }[] {
    const strip = column.strip;
    if (strip === null) return [];
    return [
      { kind: "fits" as const, rows: strip.fits, look: "bg-text-3" },
      { kind: "doesNotFit" as const, rows: strip.doesNotFit, look: "bg-problem" },
      { kind: "missing" as const, rows: strip.missing, look: "border border-rule-strong" },
    ].filter((part) => part.rows > 0);
  }
</script>

<div class="relative h-full min-h-0">
  <div
    bind:this={area}
    bind:clientWidth={viewWidth}
    bind:clientHeight={viewHeight}
    {@attach wheel}
    onscroll={scrolled}
    onkeydown={pressed}
    class="h-full overflow-auto bg-surface focus-visible:outline-none"
    role="grid"
    aria-label={label}
    aria-rowcount={cells.total === null ? -1 : rows + 1}
    aria-colcount={columns.length}
    aria-multiselectable="true"
    aria-activedescendant={drawn}
    tabindex="0"
  >
    <div class="relative" style:height="{areaHeight(extent.content) + head}px" style:width="{width}px">
      <!-- The keyboard is handled by the area, which has the focus. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        bind:this={layer}
        onfocusin={keepFocus}
        onpointerdown={pointerDown}
        onpointermove={pointerMove}
        ondblclick={(event) => {
          const place = cellAt(event);
          if (place !== null && isOnCells(event)) onedit(place, anchorOf(place));
        }}
        oncontextmenu={(event) => {
          const place = cellAt(event);
          if (place === null || !isOnCells(event)) return;
          event.preventDefault();
          onmenu(place, point(event.clientX, event.clientY), range ?? rangeOf(place, place));
        }}
        class="sticky top-0 left-0 overflow-hidden select-none"
        style:--row="{ROW}px"
        style:height="{viewHeight}px"
        style:width="{viewWidth}px"
      >
        {#each rowList as row (row % (shownRows.end - shownRows.start))}
          {const line = $derived(cells.place(row, shownColumns.start))}
          {const goes = $derived(line !== undefined && line.goes !== null)}
          <div
            role="row"
            aria-rowindex={row + 2}
            class="absolute top-0 left-0 h-(--row)"
            style:transform="translate({GUTTER - left}px, {row * ROW - top + head}px)"
          >
            {#each columnList as index (index)}
              {const column = $derived(columns[index])}
              {#if column !== undefined}
                {const cell = $derived(cells.at(row, index))}
                {const selected = $derived(range !== null && contains(range, row, index))}
                <div
                  id="{id}-{row}-{index}"
                  role="gridcell"
                  tabindex="-1"
                  aria-colindex={index + 1}
                  aria-selected={selected}
                  aria-invalid={cell?.state === "misfit" ? "true" : undefined}
                  class={[
                    "absolute h-(--row) truncate border-r border-b border-rule px-2 font-mono text-[0.8125rem] leading-(--row) whitespace-pre",
                    selected && "bg-hover",
                    !selected && (column.change === "new" || cell?.before != null) && "bg-touched",
                    (column.change === "gone" || goes) && "text-text-3 line-through",
                    isNumber(column.kind) && "text-right",
                    cell !== undefined && cell.text === null && "text-text-3",
                    !goes &&
                      cell?.state.startsWith("misfit") === true &&
                      "underline decoration-problem decoration-dotted decoration-2 underline-offset-4",
                  ]}
                  style:left="{edges[index]}px"
                  style:width="{widthAt(index)}px"
                >
                  {#if cell === undefined}
                    <span class="mt-2.5 block h-2 w-3/5 animate-late bg-rule"></span>
                  {:else}{textOf(
                      cell,
                      column,
                    )}{#if cell.before != null && cell.before.text !== null && cell.before.text !== ""}<del
                        class="ml-2 text-text-2"
                      >
                        {textOf(cell.before, column)}
                      </del>{/if}{/if}
                </div>
              {/if}
            {/each}
            <div
              role="rowheader"
              title={line === undefined
                ? undefined
                : t.table.place(line.file ?? files[line.part]?.name ?? "", numberOf(line))}
              class="absolute h-(--row) truncate border-r border-b border-rule bg-surface px-2 text-right text-[0.78125rem] leading-[calc(var(--row)-2px)] text-text-3"
              style:left="{left - GUTTER}px"
              style:width="{GUTTER}px"
            >
              {line === undefined ? "" : numberOf(line)}
              {#if line !== undefined && line.goes !== null}
                <span class="sr-only">{t.table.goes[line.goes]}</span>
              {/if}
            </div>
          </div>
        {/each}

        {#if range !== null && active !== null}
          {const first = $derived(Math.max(range.from.row, shownRows.start))}
          {const last = $derived(Math.min(range.to.row, shownRows.end))}
          <div
            aria-hidden="true"
            class="pointer-events-none absolute inset-0 overflow-hidden"
            style:left="{GUTTER}px"
            style:top="{head}px"
          >
            {#if last >= first}
              <div
                class="absolute border border-accent"
                style:left="{(edges[range.from.column] ?? 0) - left - 1}px"
                style:width="{(edges[range.to.column + 1] ?? 0) - (edges[range.from.column] ?? 0) + 1}px"
                style:top="{first * ROW - top - 1}px"
                style:height="{(last - first + 1) * ROW + 1}px"
              ></div>
            {/if}
            <div
              class="absolute border-2 border-accent"
              style:left="{(edges[active.column] ?? 0) - left - 1}px"
              style:width="{widthAt(active.column) + 1}px"
              style:top="{active.row * ROW - top - 1}px"
              style:height="{ROW + 1}px"
            ></div>
          </div>
        {/if}

        <div
          role="row"
          aria-rowindex={1}
          class="absolute top-0 left-0"
          style:height="{head}px"
          style:transform="translate({GUTTER - left}px, 0)"
        >
          {#each columnList as index (index)}
            {const column = $derived(columns[index])}
            {#if column !== undefined}
              <!-- Enter opens the column of the active cell. -->
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div
                role="columnheader"
                tabindex="-1"
                aria-colindex={index + 1}
                onclick={() => onopen(column.id)}
                oncontextmenu={(event) => {
                  event.preventDefault();
                  onheader(column.id, point(event.clientX, event.clientY));
                }}
                class={[
                  "group absolute h-full border-r border-b border-rule border-b-rule-strong hover:bg-hover",
                  column.change === "new" || column.change === "touched" ? "bg-touched" : "bg-surface",
                ]}
                style:left="{edges[index]}px"
                style:width="{widthAt(index)}px"
              >
                <div class="flex h-(--row) items-center gap-1 px-2 leading-(--row)" title={column.name}>
                  <span
                    class={[
                      "truncate font-semibold",
                      column.change === "gone" ? "text-text-3 line-through" : "text-text-2",
                    ]}
                  >
                    {column.name}
                  </span>
                  {#if column.asks}
                    <span class="font-semibold text-problem" aria-label={t.table.question}>?</span>
                  {/if}
                </div>
                {#if column.strip !== null}
                  <div class="flex h-1 gap-px px-2">
                    {#each parts(column) as part (part.kind)}
                      <button
                        type="button"
                        tabindex="-1"
                        aria-label={t.table[part.kind](part.rows)}
                        title={t.table[part.kind](part.rows)}
                        onclick={(event) => {
                          event.stopPropagation();
                          onfilter(column.id, part.kind);
                        }}
                        class={[
                          "relative min-w-1 before:absolute before:inset-x-0 before:-inset-y-1",
                          part.look,
                        ]}
                        style:flex-grow={part.rows}
                      ></button>
                    {/each}
                  </div>
                {/if}
                {#if open === column.id || chosen.includes(column.id)}
                  <div class="absolute inset-x-0 bottom-0 h-0.5 bg-accent"></div>
                {/if}
                <!-- The panel and the keyboard do not need a width, so this is only for the pointer. -->
                <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
                <div
                  onpointerdown={(event) => resize(event, column)}
                  onclick={(event) => event.stopPropagation()}
                  class="absolute inset-y-0 right-0 w-1.5 cursor-col-resize hover:bg-rule-strong"
                ></div>
              </div>
            {/if}
          {/each}
          <div
            class="absolute h-full border-r border-b border-rule border-b-rule-strong bg-surface"
            style:left="{left - GUTTER}px"
            style:width="{GUTTER}px"
          ></div>
        </div>
      </div>
    </div>
  </div>
  {#if cells.total === 0}
    <p class="pointer-events-none absolute inset-x-0 top-16 text-center text-text-3">{empty}</p>
  {/if}
  {#if cells.problem !== null}
    <div class="absolute inset-x-0 bottom-0 border-t border-rule bg-surface px-4 py-1">
      <Trouble problem={cells.problem} onretry={() => cells.retry()} />
    </div>
  {/if}
</div>
