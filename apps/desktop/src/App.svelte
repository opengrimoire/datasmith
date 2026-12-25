<!--
  @component
  The window: the list of projects, or the open project.
-->
<script lang="ts">
  import { workbench } from "./lib/project/workbench.svelte.ts";
  import Project from "./screens/Project.svelte";
  import Projects from "./screens/Projects.svelte";
</script>

{#if workbench.project === null}
  <Projects />
{:else}
  {#key workbench.project.key}
    <Project project={workbench.project} />
  {/key}
{/if}
