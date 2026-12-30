<!--
  @component
  The copies of the project, and its tables with the columns that wait for the person.
-->
<script lang="ts">
  import Plus from "@lucide/svelte/icons/plus";
  import { undecided, type Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";

  const { protection }: { protection: Protection } = $props();
  const t = $derived(preferences.t);
  const view = $derived(protection.view);
</script>

{#if view !== null && view.copies.length > 0}
  <ul class="px-3">
    {#each view.copies as copy (copy.id)}
      {const isShown = $derived(!protection.isNew && copy.id === view.copy?.id)}
      <li>
        <button
          type="button"
          aria-current={isShown ? "true" : undefined}
          onclick={() => protection.show(copy.id)}
          class={["w-full rounded-md px-2 py-1.5 text-left", isShown ? "bg-guard-bg" : "hover:bg-hover"]}
        >
          <span class="block truncate font-semibold" title={copy.name}>{copy.name}</span>
          <span class="block text-[0.78125rem] leading-4 text-text-2">
            {t.protect.receivers[copy.receiver].label}
          </span>
        </button>
      </li>
    {/each}
  </ul>
  {#if !protection.isNew}
    <div class="px-2 pt-1">
      <Button kind="quiet" onclick={() => (protection.isNew = true)}>
        <Plus size="1rem" strokeWidth={1.75} aria-hidden="true" />
        {t.protect.add}
      </Button>
    </div>
    <ul class="mx-5 mt-3 border-t border-rule pt-3 pb-6">
      {#each view.tables as table (table.id)}
        {const waiting = $derived(undecided(table).length)}
        <li>
          <button
            type="button"
            title={table.name}
            onclick={() => document.getElementById(`people-${table.id}`)?.scrollIntoView({ block: "start" })}
            class="-mx-2 flex min-h-8 w-[calc(100%+1rem)] items-center justify-between gap-2 rounded-md px-2 text-left hover:bg-hover"
          >
            <span class="min-w-0 truncate">{table.name}</span>
            {#if waiting > 0}<span class="text-problem">{preferences.count(waiting)}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/if}
