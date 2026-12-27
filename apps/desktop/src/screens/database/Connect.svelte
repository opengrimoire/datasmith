<!--
  @component
  Connects a table with another one. A person chooses which column says the same as the one that names the rows there.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { MatchInput, TableView } from "../../lib/api/generated/commands.ts";
  import { type Target, canRefer, firstPairs, isWhole } from "../../lib/project/connect.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Select from "../../lib/ui/Select.svelte";

  interface Props {
    table: TableView;
    targets: readonly Target[];
    onclose: () => void;
  }

  const { table, targets, onclose }: Props = $props();

  const t = $derived(preferences.t);
  let wanted = $state<string | null>(null);
  const target = $derived(targets.find((one) => one.id === wanted) ?? targets[0] ?? null);
  /** What the person chose. Without it, the pairs follow the key of the other table. */
  let chosen = $state.raw<readonly MatchInput[] | null>(null);
  const pairs = $derived(chosen ?? (target === null ? [] : firstPairs(table.columns, target)));
  let works = $state(false);

  function look(id: string): void {
    wanted = id;
    chosen = null;
  }

  function change(index: number, part: Partial<MatchInput>): void {
    chosen = pairs.map((pair, place) => (place === index ? { ...pair, ...part } : pair));
  }

  /** The own columns, without those that can never say the same as the column there. */
  function ownColumns(other: string): { value: string; label: string; disabled: boolean }[] {
    const there = target?.columns.find((column) => column.id === other);
    return table.columns.map((column) => ({
      value: column.id,
      label: column.name,
      disabled: there !== undefined && !canRefer(column, there),
    }));
  }

  async function connect(): Promise<void> {
    if (target === null || works) return;
    works = true;
    const columns = pairs.map((pair) => pair.own);
    const key = pairs.map((pair) => pair.other);
    const worked = await workbench.change({ type: "relate", table: table.id, columns, to: target.id, key });
    works = false;
    if (worked) onclose();
  }
</script>

{#if target !== null}
  <div class="flex flex-col gap-4">
    <Select
      label={t.database.connectWith}
      value={target.id}
      options={targets.map(({ id, name }) => ({ value: id, label: name }))}
      onchange={look}
    />
    {#each pairs as pair, index (index)}
      <div class={["flex flex-col gap-2", index > 0 && "border-t border-rule pt-3"]}>
        <div class="flex items-end gap-1">
          <div class="min-w-0 flex-1">
            <Select
              label={t.database.keyThere(target.name)}
              value={pair.other}
              options={target.columns.map(({ id, name }) => ({ value: id, label: name }))}
              disabled={target.isFixed}
              onchange={(other: string) => change(index, { other })}
            />
          </div>
          {#if index > 0 && !target.isFixed}
            <IconButton
              label={t.lookup.dropPair(index + 1)}
              icon={X}
              onclick={() => (chosen = pairs.filter((_, place) => place !== index))}
            />
          {/if}
        </div>
        <Select
          label={t.database.sameHere(table.name)}
          value={pair.own}
          options={ownColumns(pair.other)}
          onchange={(own: string) => change(index, { own })}
        />
      </div>
    {/each}
    {#if !target.isFixed}
      <div>
        <Button kind="quiet" onclick={() => (chosen = [...pairs, { own: "", other: "" }])}>
          {t.lookup.addPair}
        </Button>
      </div>
    {/if}
    <div class="flex gap-2">
      <Button kind="main" disabled={works || !isWhole(pairs)} onclick={() => void connect()}>
        {t.database.connectNow}
      </Button>
      <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
    </div>
  </div>
{/if}
