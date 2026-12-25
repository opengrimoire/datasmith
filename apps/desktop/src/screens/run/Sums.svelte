<!--
  @component
  The tables of the project with the rows that each one saves, and their sum.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";

  const { project, place }: { project: ProjectView; place: Place } = $props();
  const t = $derived(preferences.t);
  /** The sum, or `null` while a table is not counted. */
  const saved = $derived(
    project.tables.reduce<number | null>(
      (sum, { count }) => (sum === null || count === null ? null : sum + count.saved),
      0,
    ),
  );
</script>

<ul class="px-5 pb-6">
  {#each project.tables as table (table.id)}
    <li class="-mx-2 flex min-h-8 items-center justify-between gap-2 rounded px-2 hover:bg-hover">
      <button
        type="button"
        title={table.name}
        onclick={() => place.open(table.id)}
        class="min-w-0 flex-1 truncate rounded text-left"
      >
        {table.name}
      </button>
      {#if table.count !== null}<span>{preferences.count(table.count.saved)}</span>{/if}
    </li>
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
