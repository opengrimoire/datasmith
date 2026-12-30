<!--
  @component
  What a person can change about a table as a part of the database: its name, what its rows are known by, the table that
  it refers to, and columns that become a table of their own.
-->
<script lang="ts">
  import type { TableKeyView, TableView } from "../../lib/api/generated/commands.ts";
  import { targetsOf } from "../../lib/project/connect.ts";
  import { setKey, useNumber } from "../../lib/project/saving.svelte.ts";
  import Meaning from "../../lib/project/Meaning.svelte";
  import { columnsOfKey, parentOf } from "../../lib/project/structure.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import EditableName from "../../lib/ui/EditableName.svelte";
  import Panel from "../../lib/ui/Panel.svelte";
  import ColumnPicker from "../clean/ColumnPicker.svelte";
  import { keyText } from "../run/words.ts";
  import Connect from "./Connect.svelte";
  import Own from "./Own.svelte";

  interface Props {
    table: TableView;
    tables: readonly TableView[];
    keys: readonly TableKeyView[];
    onclose: () => void;
  }

  const { table, tables, keys, onclose }: Props = $props();

  const t = $derived(preferences.t);
  const key = $derived(keys.find((key) => key.table === table.id)?.key ?? null);
  const parent = $derived(parentOf(table.id, tables));
  const targets = $derived(targetsOf(table.id, tables, keys));
  let form = $state<"key" | "connect" | "own" | null>(null);
  /** The columns of the next key, in their order. */
  let picked = $state.raw<readonly string[]>([]);

  function rename(name: string): Promise<boolean> {
    return workbench.change({ type: "renameTable", table: table.id, name });
  }

  function openKey(): void {
    picked = columnsOfKey(key);
    form = "key";
  }

  function pick(column: string): void {
    picked = picked.includes(column) ? picked.filter((one) => one !== column) : [...picked, column];
  }

  async function useColumns(): Promise<void> {
    if (await setKey(table.id, { type: "columns", columns: [...picked] })) form = null;
  }

  function number(): void {
    useNumber(table.id);
    form = null;
  }
</script>

<Panel title={t.database.details(table.name)} beside {onclose}>
  <div class="flex flex-col gap-5">
    {#if form === "connect"}
      <Connect {table} {targets} onclose={() => (form = null)} />
    {:else if form === "own"}
      <Own {table} onclose={() => (form = null)} />
    {:else}
      <div class="flex flex-col gap-1">
        <span class="text-text-2">{t.database.name}</span>
        <EditableName label={t.clean.rename} value={table.name} look="font-semibold" onchange={rename} />
      </div>
      <Meaning table={table.id} column={null} value={table.meaning} />
      <div class="flex flex-col items-start gap-1">
        {#if form === "key"}
          <ColumnPicker
            label={t.database.knownBy}
            heads={table.columns}
            chosen={picked}
            onpick={pick}
            ordered
          />
          <div class="mt-2 flex flex-wrap gap-2">
            <Button kind="main" disabled={picked.length === 0} onclick={() => void useColumns()}>
              {t.database.useColumns}
            </Button>
            <Button kind="quiet" onclick={() => (form = null)}>{t.common.cancel}</Button>
          </div>
          <div class="-ml-3"><Button kind="quiet" onclick={number}>{t.run.useNumber}</Button></div>
        {:else}
          <span class="text-text-2">{t.database.knownBy}</span>
          <p class="wrap-break-word">{key === null ? t.run.looking : keyText(t, table, key)}</p>
          {#if parent !== null}
            <p class="text-text-2">{t.database.fixedKey(parent.name)}</p>
          {:else}
            <Button onclick={openKey}>{t.database.changeKey}</Button>
          {/if}
        {/if}
      </div>
      {#if form === null}
        <div class="flex flex-col items-start gap-2 border-t border-rule pt-4">
          {#if targets.length > 0}
            <Button onclick={() => (form = "connect")}>{t.database.connect}</Button>
          {/if}
          {#if table.columns.length > 1}
            <Button onclick={() => (form = "own")}>{t.database.own}</Button>
          {/if}
        </div>
      {/if}
    {/if}
  </div>
</Panel>
