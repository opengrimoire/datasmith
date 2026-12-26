<!--
  @component
  Why a table of the project could not be prepared, with a way to go on.
-->
<script lang="ts">
  import type { Problem, ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { editStep } from "../../lib/project/edit.ts";
  import { chooseOne, lookedIn } from "../../lib/project/repeated.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import Repeated from "./Repeated.svelte";

  const { problem, project, place }: { problem: Problem; project: ProjectView; place: Place } = $props();
  const t = $derived(preferences.t);

  /** Opens the step that needs another rule. It can be in a table that this one reads. */
  function change(step: string): void {
    const table = project.tables.find((one) => one.steps.some((each) => each.id === step));
    if (table !== undefined) editStep(place, { table: table.id, step });
  }
</script>

{#if problem.code === "not_unique"}
  {const step = $derived(problem.step)}
  <Repeated
    table={lookedIn(project, step)}
    rows={problem.rows}
    onchoose={() => chooseOne(project, place, step)}
  />
{:else if problem.code === "several"}
  {const step = $derived(problem.step)}
  <div role="alert" class="flex min-w-0 flex-col items-start gap-1 py-1">
    <p class="text-problem">{t.pivot.shared(problem.rows)}</p>
    <Button onclick={() => change(step)}>{t.steps.change}</Button>
  </div>
{:else}
  <Trouble {problem} onretry={() => void workbench.act("prepare", {})} />
{/if}
