<!--
  @component
  The long work of the project when it did not finish: what went wrong, and how to go on.
-->
<script lang="ts">
  import type { ProjectView } from "../lib/api/generated/commands.ts";
  import { workbench } from "../lib/project/workbench.svelte.ts";
  import { preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";
  import Trouble from "../lib/ui/Trouble.svelte";

  const { project }: { project: ProjectView } = $props();

  const t = $derived(preferences.t);
  const last = $derived(project.status.busy ? null : (project.status.work?.state ?? null));
</script>

{#if workbench.work === null && project.problem !== null}
  <div class="shrink-0 border-b border-rule px-4">
    <Trouble problem={project.problem} onretry={() => void workbench.act("prepare", {})} />
  </div>
{:else if workbench.work === null && last === "cancelled"}
  <div class="flex min-h-9 shrink-0 items-center gap-2 border-b border-rule px-4">
    <p>{t.project.stopped}</p>
    <Button kind="quiet" onclick={() => void workbench.act("prepare", {})}>{t.project.goOn}</Button>
  </div>
{/if}
