<!--
  @component
  The long work of the project beside the tabs: how far it is, and how to stop it. It has its own space there, so
  nothing moves when it comes and goes.
-->
<script lang="ts">
  import { workbench } from "../lib/project/workbench.svelte.ts";
  import { preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";

  /** Work that ends before this time does not appear. In milliseconds. */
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
</script>

{#if work !== null && isLate}
  <div class="flex items-center gap-2">
    <span id="work" class="whitespace-nowrap text-text-2">{t.project.work[work.state]}</span>
    <div
      role="progressbar"
      aria-labelledby="work"
      aria-valuenow={part ?? undefined}
      aria-valuemin={0}
      aria-valuemax={100}
      class="h-1 w-16 bg-rule"
    >
      {#if part !== null}<div class="h-full bg-accent" style:width="{part}%"></div>{/if}
    </div>
    <span class="w-9 text-right text-text-2">{part === null ? "" : `${part}%`}</span>
    <Button kind="quiet" onclick={() => void workbench.act("stop", {})}>{t.common.stop}</Button>
  </div>
{/if}
