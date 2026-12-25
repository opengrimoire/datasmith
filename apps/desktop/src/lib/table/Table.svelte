<!--
  @component
  A table of any length. It draws only the visible cells, inside a layer that stays in place while the area scrolls.
-->
<script lang="ts">
  import { type ReadBlock, Cells } from "./cells.svelte.ts";
  import { areaHeight, clamp, columnEdges, ratio, visibleColumns, visibleRows } from "./scroll.ts";

  interface Column {
    name: string;
    width: number;
  }

  interface Props {
    /** What the table has, for a person who cannot see it. */
    label: string;
    rows: number;
    columns: readonly Column[];
    read: ReadBlock;
  }

  const { label, rows, columns, read }: Props = $props();

  /** Height of a row and of the header, in pixels. */
  const ROW = 28;
  /** Rows that are ready above and below the visible ones. */
  const EXTRA = 8;

  const cells = $derived(new Cells(read));
  const edges = $derived(columnEdges(columns.map((column) => column.width)));
  const width = $derived(edges.at(-1) ?? 0);

  let area = $state<HTMLDivElement>();
  let viewWidth = $state(0);
  let viewHeight = $state(0);
  let top = $state(0);
  let left = $state(0);

  const extent = $derived({ content: rows * ROW, view: Math.max(0, viewHeight - ROW) });
  const step = $derived(ratio(extent));
  const shownRows = $derived(visibleRows(top, extent.view, ROW, rows, EXTRA));
  const shownColumns = $derived(visibleColumns(edges, left, viewWidth));
  const rowList = $derived(list(shownRows.start, shownRows.end));
  const columnList = $derived(list(shownColumns.start, shownColumns.end));

  $effect(() => {
    cells.want(shownRows, shownColumns);
  });

  function list(start: number, end: number): number[] {
    return Array.from({ length: end - start }, (_, index) => start + index);
  }

  /** The scroll bar moved. Our own moves are ignored, because they already have an exact position. */
  function scrolled(): void {
    if (area === undefined) return;
    left = area.scrollLeft;
    if (Math.abs(area.scrollTop - top / step) >= 1) top = clamp(area.scrollTop * step, extent);
  }

  /** In a table above the limit, the wheel moves rows and not the scroll bar. Without this it would jump over rows. */
  function wheel(node: HTMLDivElement): () => void {
    const turn = (event: WheelEvent): void => {
      if (step === 1 || event.ctrlKey || event.deltaY === 0) return;
      event.preventDefault();
      const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? ROW : 1;
      top = clamp(top + event.deltaY * unit, extent);
      node.scrollTop = top / step;
      node.scrollLeft += event.deltaX * unit;
    };
    node.addEventListener("wheel", turn, { passive: false });
    return () => {
      node.removeEventListener("wheel", turn);
    };
  }
</script>

<div
  bind:this={area}
  bind:clientWidth={viewWidth}
  bind:clientHeight={viewHeight}
  {@attach wheel}
  onscroll={scrolled}
  class="h-full overflow-auto bg-surface"
  role="grid"
  aria-label={label}
  aria-rowcount={rows + 1}
  aria-colcount={columns.length}
  tabindex="0"
>
  <div class="relative" style:height="{areaHeight(extent.content) + ROW}px" style:width="{width}px">
    <div
      class="sticky top-0 left-0 overflow-hidden"
      style:height="{viewHeight}px"
      style:width="{viewWidth}px"
    >
      {#each rowList as row (row % (shownRows.end - shownRows.start))}
        <div
          role="row"
          aria-rowindex={row + 2}
          class="absolute top-0 left-0 h-7"
          style:transform="translate({-left}px, {row * ROW - top + ROW}px)"
        >
          {#each columnList as column (column)}
            {const text = $derived(cells.at(row, column))}
            <div
              role="gridcell"
              aria-colindex={column + 1}
              class={[
                "absolute h-7 truncate border-r border-b border-rule px-2 font-mono text-[0.8125rem] leading-7",
                text === null && "text-text-3",
              ]}
              style:left="{edges[column]}px"
              style:width="{columns[column]?.width}px"
            >
              {text === null ? "–" : (text ?? "")}
            </div>
          {/each}
        </div>
      {/each}
      <div
        role="row"
        aria-rowindex={1}
        class="absolute top-0 left-0 h-7 bg-surface"
        style:transform="translate({-left}px, 0)"
        style:width="{width}px"
      >
        {#each columnList as column (column)}
          <div
            role="columnheader"
            aria-colindex={column + 1}
            class="absolute h-7 truncate border-r border-b border-rule-strong bg-surface px-2 font-semibold text-text-2 leading-7"
            style:left="{edges[column]}px"
            style:width="{columns[column]?.width}px"
          >
            {columns[column]?.name}
          </div>
        {/each}
      </div>
    </div>
  </div>
</div>
