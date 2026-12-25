<!--
  @component
  The long work of the project in one line: how far it is, how to stop it, and how to go on.
-->
<script lang="ts">
  import type { ProjectView } from "../lib/api/generated/commands.ts";
  import { workbench } from "../lib/project/workbench.svelte.ts";
  import { preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";
  import Trouble from "../lib/ui/Trouble.svelte";

  const { project }: { project: ProjectView } = $props();

  /** Work that ends before this time does not appear, because the line would move the page. In milliseconds. */
  const LATE = 500;

  const t = $derived(preferences.t);
  const work = $derived(workbench.work);
  /** The part that is done, in percent, when somebody knows it. */
  const part = $derived(
    work === null || work.all === 0 ? null : Math.min(100, Math.floor((work.done / work.all) * 100)),
  );
  const works = $derived(work !== null);
  let isLate = $state(false);

  $effect(() => {
    if (!works) return;
    const timer = setTimeout(() => (isLate = true), LATE);
    return () => {
      clearTimeout(timer);
      isLate = false;
    };
  });

  const last = $derived(project.status.busy ? null : (project.status.work?.state ?? null));
</script>

{#if work !== null && isLate}
  <div class="flex min-h-9 shrink-0 items-center gap-3 border-b border-rule px-4">
    <span id="work">{t.project.work[work.state]}</span>
    <div
      role="progressbar"
      aria-labelledby="work"
      aria-valuenow={part ?? undefined}
      aria-valuemin={0}
      aria-valuemax={100}
      class="h-1 w-40 bg-rule"
    >
      {#if part !== null}<div class="h-full bg-accent" style:width="{part}%"></div>{/if}
    </div>
    {#if part !== null}<span class="text-text-2">{part}%</span>{/if}
    <Button kind="quiet" onclick={() => void workbench.act("stop", {})}>{t.common.stop}</Button>
  </div>
{:else if work === null && project.problem !== null}
  <div class="shrink-0 border-b border-rule px-4">
    <Trouble problem={project.problem} onretry={() => void workbench.act("prepare", {})} />
  </div>
{:else if last === "cancelled"}
  <div class="flex min-h-9 shrink-0 items-center gap-2 border-b border-rule px-4">
    <p>{t.project.stopped}</p>
    <Button kind="quiet" onclick={() => void workbench.act("prepare", {})}>{t.project.goOn}</Button>
  </div>
{/if}
