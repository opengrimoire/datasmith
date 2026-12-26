<!--
  @component
  Why a table of the project could not be prepared, with a way to go on.
-->
<script lang="ts">
  import type { Problem, ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { chooseOne, lookedIn } from "../../lib/project/repeated.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import Repeated from "./Repeated.svelte";

  const { problem, project, place }: { problem: Problem; project: ProjectView; place: Place } = $props();
</script>

{#if problem.code === "not_unique"}
  {const step = $derived(problem.step)}
  <Repeated
    table={lookedIn(project, step)}
    rows={problem.rows}
    onchoose={() => chooseOne(project, place, step)}
  />
{:else}
  <Trouble {problem} onretry={() => void workbench.act("prepare", {})} />
{/if}
