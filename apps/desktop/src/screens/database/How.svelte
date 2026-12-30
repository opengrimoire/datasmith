<!--
  @component
  What a run makes, what it does with a database that is already there, and the answers that a person gave
  about its rows.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type {
    BlanksChoice,
    DestinationKind,
    OthersChoice,
    SavingView,
    ServerInput,
    TableKeyView,
    TableView,
    WayChoice,
  } from "../../lib/api/generated/commands.ts";
  import ServerForm from "../../lib/project/ServerForm.svelte";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import { isDatabase, placeName } from "../run/words.ts";

  interface Props {
    view: SavingView;
    tables: readonly { table: TableView; key: TableKeyView }[];
    /** Shows a table where its key can change. */
    onkey: (table: string) => void;
    /** True while a person writes another server. */
    isConnecting: boolean;
  }

  let { view, tables, onkey, isConnecting = $bindable() }: Props = $props();

  const KINDS: readonly DestinationKind[] = ["sqlite", "postgres", "excel", "csv", "parquet"];
  const WAYS: readonly WayChoice[] = ["replace", "add", "update"];
  const t = $derived(preferences.t);
  const kinds = $derived(KINDS.map((kind) => ({ value: kind, ...t.database.kinds[kind] })));
  const ways = $derived(WAYS.map((way) => ({ value: way, ...t.database.ways[way] })));
  const others = $derived<{ value: OthersChoice; label: string }[]>([
    { value: "update", label: t.run.useFiles },
    { value: "keep", label: t.run.keepDatabase },
  ]);
  const blanks = $derived<{ value: BlanksChoice; label: string }[]>([
    { value: "keep", label: t.run.keepDatabase },
    { value: "empty", label: t.run.emptyDatabase },
  ]);

  /** True when values of the database can change. */
  function changes(key: TableKeyView): boolean {
    return view.way === "update" || (view.way === "add" && key.others === "update");
  }

  /** The tables with something to say. The rest needs no decision before a run finds one. */
  const shown = $derived(
    tables.flatMap(({ table, key }) => {
      if (view.way === "replace" || key.key === null) return [];
      const hasKey = key.key.type === "columns";
      const one = {
        id: table.id,
        name: table.name,
        needsKey: !hasKey && key.joins,
        isOnlyNew: !hasKey && !key.joins && view.way === "update",
        others: hasKey && view.way === "add" ? key.others : null,
        blanks: hasKey && changes(key) ? key.blanks : null,
      };
      return one.needsKey || one.isOnlyNew || one.others !== null || one.blanks !== null ? [one] : [];
    }),
  );
</script>

{#snippet answer<Value extends string>(
  label: string,
  value: Value,
  options: readonly { value: Value; label: string }[],
  onchange: (value: Value) => void,
)}
  <div class="flex flex-wrap items-center gap-x-2">
    <span class="wrap-break-word text-text-2">{label}</span>
    <Select {label} showLabel={false} inline {value} {options} {onchange} />
  </div>
{/snippet}

<div class="flex max-w-3xl flex-col gap-1 pt-3">
  {@render answer(t.database.kind, view.kind, kinds, (kind: DestinationKind) => {
    if (kind !== view.kind) void workbench.change({ type: "setDestination", kind });
  })}
  {#if view.kind === "postgres" && (view.server === null || isConnecting)}
    <ServerForm
      server={view.server}
      isDestination
      onconnect={async (input: ServerInput) => {
        await call("use_server", input);
        await workbench.refresh();
        isConnecting = false;
      }}
      oncancel={view.server === null ? undefined : () => (isConnecting = false)}
    />
  {/if}
  {#if isDatabase(view.kind)}
    {@render answer(t.database.how, view.way, ways, (way: WayChoice) => {
      if (way !== view.way) void workbench.change({ type: "setWay", way });
    })}
  {/if}
  {#if shown.length > 0}
    <ul class="mt-2 border-t border-rule">
      {#each shown as one (one.id)}
        <li class="flex flex-col items-start gap-1 border-b border-rule py-2.5">
          {#if one.needsKey}
            <p class="max-w-prose">{t.run.needsKey(placeName(view.kind, view.place), one.name)}</p>
            <Button onclick={() => onkey(one.id)}>{t.run.chooseKey}</Button>
          {:else if one.isOnlyNew}
            <p class="max-w-prose">{t.database.onlyNew(one.name)}</p>
          {/if}
          {#if one.others !== null}
            {@render answer(t.database.otherValues(one.name), one.others, others, (choice: OthersChoice) => {
              if (choice !== one.others) void workbench.change({ type: "setOthers", table: one.id, choice });
            })}
          {/if}
          {#if one.blanks !== null}
            {@render answer(t.database.blankValues(one.name), one.blanks, blanks, (choice: BlanksChoice) => {
              if (choice !== one.blanks) void workbench.change({ type: "setBlanks", table: one.id, choice });
            })}
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>
