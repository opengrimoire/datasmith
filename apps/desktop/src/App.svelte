<script lang="ts">
  import { call } from "./lib/api/client.ts";
  import type { Block } from "./lib/table/cells.svelte.ts";
  import Table from "./lib/table/Table.svelte";

  const name = "DataSmith";
  const table = "wide";
  const columns = Array.from({ length: 200 }, (_, index) => ({ name: `Column ${index + 1}`, width: 160 }));

  /** The proof of the window: the address after `#` is the folder with the working data. */
  let folder = $state("");
  const opened = $derived(folder === "" ? null : call("open_table", { folder, file: "work.duckdb", table }));

  async function read(block: Block): Promise<(string | null)[][]> {
    return (await call("table_page", { table, ...block })).cells;
  }

  function follow(): void {
    folder = decodeURIComponent(location.hash.slice(1));
  }
  follow();
</script>

<svelte:window onhashchange={follow} />

<main class="flex h-full flex-col">
  <h1 class="p-3 text-xl font-semibold">{name}</h1>
  <div class="min-h-0 flex-1">
    {#await opened then shape}
      {#if shape !== null}
        <Table label={table} rows={shape.rows} {columns} {read} />
      {/if}
    {:catch}
      <p class="p-3 text-danger">The table could not open.</p>
    {/await}
  </div>
</main>
