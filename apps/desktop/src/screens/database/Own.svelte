<!--
  @component
  Moves columns that say the same for each value of a key to a table of their own.
-->
<script lang="ts">
  import type { TableView } from "../../lib/api/generated/commands.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import ColumnPicker from "../clean/ColumnPicker.svelte";

  const { table, onclose }: { table: TableView; onclose: () => void } = $props();

  const t = $derived(preferences.t);
  let name = $state("");
  let key = $state.raw<readonly string[]>([]);
  let moved = $state.raw<readonly string[]>([]);
  let works = $state(false);
  const others = $derived(table.columns.filter((column) => !key.includes(column.id)));
  const keyNames = $derived(
    t.common.list(key.map((id) => table.columns.find((column) => column.id === id)?.name ?? "")),
  );
  const isFinished = $derived(name.trim() !== "" && key.length > 0 && moved.length > 0);

  const without = (list: readonly string[], one: string): string[] => list.filter((each) => each !== one);

  function pickKey(column: string): void {
    key = key.includes(column) ? without(key, column) : [...key, column];
    moved = without(moved, column);
  }

  function pickMoved(column: string): void {
    moved = moved.includes(column) ? without(moved, column) : [...moved, column];
  }

  async function split(): Promise<void> {
    if (!isFinished || works) return;
    works = true;
    // The columns keep the order that they have in the table.
    const columns = others.flatMap(({ id }) => (moved.includes(id) ? [id] : []));
    const worked = await workbench.change({
      type: "split",
      table: table.id,
      name: name.trim(),
      key: [...key],
      columns,
    });
    works = false;
    if (worked) onclose();
  }
</script>

<div class="flex flex-col gap-4">
  <Field label={t.database.ownName} bind:value={name} />
  <ColumnPicker label={t.database.ownKey} heads={table.columns} chosen={key} onpick={pickKey} ordered />
  {#if key.length > 0}
    <ColumnPicker label={t.database.ownColumns(keyNames)} heads={others} chosen={moved} onpick={pickMoved} />
  {/if}
  <div class="flex gap-2">
    <Button kind="main" disabled={works || !isFinished} onclick={() => void split()}>
      {t.database.ownNow}
    </Button>
    <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
  </div>
</div>
