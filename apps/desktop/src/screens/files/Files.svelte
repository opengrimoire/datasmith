<!--
  @component
  The visible file.
-->
<script lang="ts">
  import type { ProjectView } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Draft from "./Draft.svelte";
  import Source from "./Source.svelte";

  const { project, place }: { project: ProjectView; place: Place } = $props();
  const file = $derived(place.file);
</script>

{#if file?.type === "draft"}
  {#key file.id}<Draft id={file.id} {project} {place} />{/key}
{:else if place.source !== null}
  <Source source={place.source} {project} {place} />
{:else}
  <p class="p-6 text-text-2">{preferences.t.files.none}</p>
{/if}
