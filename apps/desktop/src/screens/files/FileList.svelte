<!--
  @component
  The files of a project. The ones that wait for the person come first.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Chosen, Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import DropField from "../../lib/ui/DropField.svelte";

  const { project, place }: { project: ProjectView; place: Place } = $props();
  const t = $derived(preferences.t);

  function isShown(file: Exclude<Chosen, { type: "server" }>): boolean {
    const now = place.file;
    return now !== null && now.type === file.type && "id" in now && now.id === file.id;
  }

  async function add(paths: string[]): Promise<void> {
    const [first] = await workbench.read(paths);
    if (first !== undefined) place.file = { type: "draft", id: first };
    place.tab = "files";
  }
</script>

{#snippet item(file: Exclude<Chosen, { type: "server" }>, name: string, isProblem: boolean)}
  <li>
    <button
      type="button"
      aria-current={isShown(file) ? "true" : undefined}
      title={name}
      onclick={() => (place.file = file)}
      class={[
        "block h-8 w-full truncate border-l-2 pr-3 pl-[1.125rem] text-left hover:bg-hover",
        isShown(file) ? "border-accent font-semibold" : "border-transparent",
        isProblem && "text-danger",
      ]}
    >
      {name}
    </button>
  </li>
{/snippet}

{#if project.drafts.length > 0}
  <h2 class="px-5 pb-1 text-text-2">{t.files.waiting}</h2>
  <ul class="mb-4">
    {#each project.drafts as draft (draft.id)}
      {@render item({ type: "draft", id: draft.id }, draft.name, draft.problem !== null)}
    {/each}
  </ul>
{/if}
{#if project.sources.length > 0}
  <h2 class="px-5 pb-1 text-text-2">{t.files.list}</h2>
  <ul class="mb-4">
    {#each project.sources as source (source.id)}
      {const isProblem = $derived(source.areas.some((area) => area.problem !== null))}
      {@render item({ type: "source", id: source.id }, source.name, isProblem)}
    {/each}
  </ul>
{/if}
<div class="px-3 pb-3">
  <DropField small onfiles={add} />
  <div class="flex justify-center pt-1">
    <Button
      kind="quiet"
      onclick={() => {
        place.file = { type: "server" };
        place.tab = "files";
      }}
    >
      {t.files.useServer}
    </Button>
  </div>
</div>
