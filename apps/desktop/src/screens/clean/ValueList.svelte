<!--
  @component
  Some values of a column, one below the other.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { ColumnKind } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import ValueField from "./ValueField.svelte";

  interface Props {
    kind: ColumnKind;
    values: readonly string[];
    onchange: (values: string[]) => void;
  }

  const { kind, values, onchange }: Props = $props();

  const t = $derived(preferences.t);

  function write(place: number, value: string): void {
    const next = [...values];
    next[place] = value;
    onchange(next);
  }
</script>

<div class="-m-1 flex max-h-80 flex-col gap-1 overflow-y-auto p-1">
  <!-- The last field is always empty, for the next value. -->
  {#each [...values, ""] as value, place (place)}
    <div class="flex items-center gap-1">
      <span class="w-5 shrink-0 text-center text-text-2">{place > 0 ? t.forms.or : ""}</span>
      <div class="min-w-0 flex-1">
        <ValueField
          label={t.forms.value(place + 1)}
          {kind}
          {value}
          onchange={(value: string) => write(place, value)}
        />
      </div>
      <span class="w-8 shrink-0">
        {#if place < values.length}
          <IconButton
            label={t.forms.dropPair(place + 1)}
            icon={X}
            onclick={() => onchange(values.toSpliced(place, 1))}
          />
        {/if}
      </span>
    </div>
  {/each}
</div>
