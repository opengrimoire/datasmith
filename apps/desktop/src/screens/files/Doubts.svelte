<!--
  @component
  The questions about the rows of a table in a file. An answered one becomes a word that can still change.
-->
<script lang="ts">
  import type { AreaDoubt, RowChoice, RowChoices } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import { ROW_CHOICES, ROW_DOUBTS } from "./doubts.ts";

  interface Props {
    open: readonly AreaDoubt[];
    choices: RowChoices;
    /** Rows of each kind, or `null` when they are not counted. */
    counts: Record<(typeof ROW_DOUBTS)[number], number> | null;
    disabled: boolean;
    onanswer: (doubt: AreaDoubt, choice: RowChoice) => void;
  }

  const { open, choices, counts, disabled, onanswer }: Props = $props();
  const t = $derived(preferences.t);
  const others = $derived((["letters", "header"] as const).filter((doubt) => open.includes(doubt)));
  const rows = $derived(
    ROW_DOUBTS.filter((doubt) => open.includes(doubt) || (counts !== null && counts[doubt] > 0)),
  );
</script>

{#if others.length > 0 || rows.length > 0}
  <ul class="flex flex-col gap-1">
    {#each others as doubt (doubt)}
      <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span class="text-problem">{t.files.doubts[doubt]}</span>
        <Button {disabled} onclick={() => onanswer(doubt, "keep")}>{t.files.yes}</Button>
      </li>
    {/each}
    {#each rows as doubt (doubt)}
      {const text = $derived(t.files.doubts[doubt](counts?.[doubt] ?? null))}
      <li class="flex flex-wrap items-center gap-x-3 gap-y-1">
        {#if open.includes(doubt)}
          <span class="text-problem">{text}</span>
          <span class="flex gap-1">
            {#each ROW_CHOICES as choice (choice)}
              <Button {disabled} onclick={() => onanswer(doubt, choice)}>{t.files.choices[choice]}</Button>
            {/each}
          </span>
        {:else}
          <span class="text-text-2">{text}</span>
          <Select
            inline
            label={text}
            value={choices[doubt]}
            options={ROW_CHOICES.map((value) => ({ value, label: t.files.choices[value] }))}
            {disabled}
            onchange={(choice: RowChoice) => onanswer(doubt, choice)}
          />
        {/if}
      </li>
    {/each}
  </ul>
{/if}
