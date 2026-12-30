<!--
  @component
  The window: the list of projects, or the open project.
-->
<script lang="ts">
  import { workbench } from "./lib/project/workbench.svelte.ts";
  import { scale } from "./lib/ui/scale.svelte.ts";
  import Project from "./screens/Project.svelte";
  import Projects from "./screens/Projects.svelte";
</script>

<div {@attach scale.follow} class="invisible absolute h-[1rem]" aria-hidden="true"></div>
{#if workbench.project === null}
  <Projects />
{:else}
  {#key workbench.project.key}
    <Project project={workbench.project} />
  {/key}
{/if}
