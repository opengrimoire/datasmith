<!--
  @component
  The other table where a step looks, how a row finds its partner there, and the columns that come.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { ColumnHead, StepInput } from "../../lib/api/generated/commands.ts";
  import {
    type LookupInput,
    type Other,
    canMatch,
    withOwn,
    withTable,
    withTaken,
  } from "../../lib/project/lookup.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import ColumnPicker from "./ColumnPicker.svelte";

  interface Props {
    input: LookupInput;
    heads: readonly ColumnHead[];
    others: readonly Other[];
    onchange: (input: StepInput) => void;
  }

  const { input, heads, others, onchange }: Props = $props();

  const t = $derived(preferences.t);
  const other = $derived(others.find((one) => one.id === input.table));

  function look(table: string): void {
    const next = others.find((one) => one.id === table);
    if (next !== undefined) onchange(withTable(input, next, heads));
  }

  function match(index: number, column: string): void {
    onchange({
      ...input,
      pairs: input.pairs.map((pair, place) => (place === index ? { ...pair, other: column } : pair)),
    });
  }

  function take(id: string): void {
    const column = other?.columns.find((one) => one.id === id);
    if (column !== undefined) onchange(withTaken(input, column, heads));
  }

  /** The columns there, without those that can never say the same as the column here. */
  function partnersOf(own: string): { value: string; label: string; disabled: boolean }[] {
    const kind = heads.find((head) => head.id === own)?.kind;
    return (other?.columns ?? []).map((column) => ({
      value: column.id,
      label: column.name,
      disabled: kind !== undefined && !canMatch(kind, column.kind),
    }));
  }
</script>

<Select
  label={t.lookup.table}
  value={input.table}
  options={others.map(({ id, name }) => ({ value: id, label: name }))}
  onchange={look}
/>
<div role="group" aria-label={t.lookup.pairs} class="flex flex-col gap-3">
  {#each input.pairs as pair, index (index)}
    <div class="flex items-end gap-1">
      <div class="flex min-w-0 flex-1 flex-col gap-1">
        <Select
          label={index === 0 ? t.lookup.own : t.lookup.ownAt(index + 1)}
          showLabel={index === 0}
          value={pair.own}
          options={heads.map((head) => ({ value: head.id, label: head.name }))}
          onchange={(column: string) => onchange(withOwn(input, index, column, heads, other))}
        />
        <Select
          label={index === 0
            ? t.lookup.there(other?.name ?? "")
            : t.lookup.thereAt(other?.name ?? "", index + 1)}
          showLabel={index === 0}
          value={pair.other}
          options={partnersOf(pair.own)}
          onchange={(column: string) => match(index, column)}
        />
      </div>
      {#if input.pairs.length > 1}
        <IconButton
          label={t.lookup.dropPair(index + 1)}
          icon={X}
          onclick={() => onchange({ ...input, pairs: input.pairs.toSpliced(index, 1) })}
        />
      {/if}
    </div>
  {/each}
  <div class="-mt-2 -ml-3">
    <Button
      kind="quiet"
      onclick={() => onchange({ ...input, pairs: [...input.pairs, { own: "", other: "" }] })}
    >
      {t.lookup.addPair}
    </Button>
  </div>
</div>
<ColumnPicker
  label={t.lookup.take}
  heads={other?.columns ?? []}
  chosen={input.take.map((one) => one.column)}
  onpick={take}
/>
