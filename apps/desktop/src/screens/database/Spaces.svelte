<!--
  @component
  The tables with extra spaces in their values. They can hide that two tables belong together, so they are said here
  too, and not only where the values are cleaned.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { openSuggestion } from "../../lib/project/suggestions.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";

  const { project, place }: { project: ProjectView; place: Place } = $props();

  const t = $derived(preferences.t);
  const found = $derived(
    project.tables.flatMap((table) =>
      table.suggestions.flatMap((suggestion) =>
        suggestion.type === "spaces" ? [{ table, suggestion }] : [],
      ),
    ),
  );
</script>

{#if found.length > 0 && project.tables.length > 1}
  <ul class="flex max-w-3xl flex-col gap-4">
    {#each found as { table, suggestion } (table.id)}
      <li class="flex flex-col items-start gap-2">
        <p class="max-w-[68ch] wrap-break-word">{t.database.spaces(table.name, suggestion.cells)}</p>
        <Button onclick={() => openSuggestion(t, place, table, suggestion)}>{t.database.cleanSpaces}</Button>
      </li>
    {/each}
  </ul>
{/if}
