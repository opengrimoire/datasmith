<!--
  @component
  The tables of the project with the rows that each one saves, and their sum.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";

  interface Props {
    project: ProjectView;
    /** The table that the person looks at. */
    chosen?: string | null;
    onchoose: (table: string) => void;
  }

  const { project, chosen = null, onchoose }: Props = $props();
  const t = $derived(preferences.t);
  /** The sum, or `null` while a table is not counted. */
  const saved = $derived(
    project.tables.reduce<number | null>(
      (sum, { count }) => (sum === null || count === null ? null : sum + count.rows),
      0,
    ),
  );
</script>

<ul class="px-5 pb-6">
  {#each project.tables as table (table.id)}
    <li class="-mx-2 flex min-h-8 items-center justify-between gap-2 rounded-md px-2 hover:bg-hover">
      <button
        type="button"
        title={table.name}
        aria-current={table.id === chosen ? "true" : undefined}
        onclick={() => onchoose(table.id)}
        class={["min-w-0 flex-1 truncate rounded-md text-left", table.id === chosen && "font-semibold"]}
      >
        {table.name}
      </button>
      {#if table.count !== null}<span>{preferences.count(table.count.rows)}</span>{/if}
    </li>
    {#if table.count !== null && table.count.setAside > 0}
      <li class="-mt-1 pb-1 text-right text-[0.78125rem] leading-4 text-problem">
        {t.run.counts.setAside(table.count.setAside)}
      </li>
    {/if}
  {/each}
  {#if saved !== null}
    <li
      class="mt-1 flex min-h-9 items-center justify-between gap-2 border-t border-rule-strong font-semibold"
    >
      <span>{t.steps.saved}</span>
      <span>{preferences.count(saved)}</span>
    </li>
  {/if}
</ul>
