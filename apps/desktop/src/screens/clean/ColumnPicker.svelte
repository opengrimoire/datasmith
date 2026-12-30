<!--
  @component
  The columns of a table, to choose some of them. With `ordered`, the order of the choice is visible.
-->
<script lang="ts">
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Check from "../../lib/ui/Check.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import { plain } from "../../lib/ui/list.ts";

  interface Props {
    /** What the columns are for. */
    label?: string;
    heads: readonly { id: string; name: string }[];
    chosen: readonly string[];
    onpick: (column: string) => void;
    ordered?: boolean;
  }

  const { label, heads, chosen, onpick, ordered = false }: Props = $props();

  /** Columns that a person can look through without a search. */
  const MOST = 12;

  const id = $props.id();
  const t = $derived(preferences.t);
  let search = $state("");
  const shown = $derived(heads.filter((head) => plain(head.name).includes(plain(search.trim()))));
</script>

<div role="group" aria-labelledby="{id}-label" class="flex min-w-0 flex-col gap-1">
  <span id="{id}-label" class="text-text-2">{label ?? t.forms.columns}</span>
  {#if heads.length > MOST}
    <Field label={t.forms.search} showLabel={false} placeholder={t.forms.search} bind:value={search} />
  {/if}
  <div class="-mx-1 flex max-h-60 flex-col overflow-y-auto">
    {#each shown as head (head.id)}
      {const place = $derived(chosen.indexOf(head.id))}
      <Check checked={place >= 0} onchange={() => onpick(head.id)}>
        <span class="min-w-0 flex-1 truncate" title={head.name}>{head.name}</span>
        {#if ordered && place >= 0}
          <span class="text-[0.78125rem] text-text-3">{preferences.count(place + 1)}</span>
        {/if}
      </Check>
    {:else}
      <p class="px-1 text-text-3">{t.common.nothingFound}</p>
    {/each}
  </div>
</div>
