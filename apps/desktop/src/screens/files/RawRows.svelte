<!--
  @component
  The rows of a file as they are, with the table that the app found. A row number says where the table starts.
-->
<script lang="ts">
  import type { DraftTableView, RawRowView, TableStart } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Menu from "../../lib/ui/Menu.svelte";

  interface Props {
    label: string;
    rows: readonly RawRowView[];
    /** The table that is marked. */
    table: DraftTableView | null;
    disabled: boolean;
    /** Takes the row with the names. Nothing when the file itself says what the names are. */
    onstart: ((start: TableStart) => void) | null;
  }

  const { label, rows, table, disabled, onstart }: Props = $props();

  /** Most columns that are drawn, because a person only has to recognize the row with the names. */
  const MOST = 40;

  const t = $derived(preferences.t);
  const columns = $derived(rows.reduce((most, row) => Math.max(most, row.cells.length), 0));
  const places = $derived(Array.from({ length: Math.min(columns, MOST) }, (_, place) => place));
  let menu = $state.raw<{ row: number; anchor: Element } | null>(null);

  function isHeader(row: number): boolean {
    const header = table?.header ?? null;
    return header !== null && row >= header[0] && row <= header[1];
  }

  function isData(row: number): boolean {
    return table !== null && row >= table.rows[0] && row <= table.rows[1];
  }

  function openMenu(row: number, event: MouseEvent): void {
    if (event.currentTarget instanceof Element) menu = { row, anchor: event.currentTarget };
  }
</script>

<!-- The area scrolls, so the keyboard must be able to reach it. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="overflow-x-auto border-y border-rule" role="region" aria-label={label} tabindex="0">
  <table class="border-separate border-spacing-0 font-mono text-[0.8125rem] leading-7">
    <tbody>
      {#each rows as row (row.number)}
        {const header = $derived(isHeader(row.number))}
        <tr
          class={[
            header && "font-semibold",
            !header && !isData(row.number) && "text-text-3",
            row.hidden && "italic",
          ]}
        >
          <th scope="row" class="sticky left-0 border-r border-b border-rule bg-surface p-0 font-normal">
            {#if onstart === null}
              <div class="h-7 w-16 px-2 text-right font-sans text-[0.78125rem] text-text-3">
                {isHeader(row.number) ? "" : row.number - 1}
              </div>
            {:else}
              <button
                type="button"
                {disabled}
                aria-haspopup="menu"
                aria-label={t.files.rowActions(row.number)}
                onclick={(event) => openMenu(row.number, event)}
                class="h-7 w-16 px-2 text-right font-sans text-[0.78125rem] text-text-3 hover:bg-hover hover:text-text"
              >
                {row.number}
              </button>
            {/if}
          </th>
          {#each places as place (place)}
            <td
              class={[
                "h-7 max-w-64 min-w-16 truncate border-r border-b px-2 whitespace-pre",
                header ? "border-rule border-b-accent" : "border-rule",
              ]}
              title={row.cells[place]}
            >
              {row.cells[place] ?? ""}
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
{#if columns > MOST}
  <p class="px-6 py-1 text-[0.78125rem] leading-4 text-text-3">{t.files.moreColumns(columns - MOST)}</p>
{/if}

{#if menu !== null && onstart !== null}
  {const { row, anchor } = $derived(menu)}
  <Menu
    label={t.files.rowActions(row)}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      { label: t.files.startHere, act: () => onstart({ row, headerRows: 1 }) },
      { label: t.files.startHereTwo, act: () => onstart({ row, headerRows: 2 }) },
      { label: t.files.startWithout, act: () => onstart({ row, headerRows: 0 }) },
    ]}
  />
{/if}
