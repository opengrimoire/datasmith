<!--
  @component
  The visible file.
-->
<script lang="ts">
  import { problemOf } from "../../lib/api/client.ts";
  import type { ProjectView, ServerInput } from "../../lib/api/generated/commands.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import ServerForm from "../../lib/project/ServerForm.svelte";
  import { readServer } from "../../lib/project/start.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Draft from "./Draft.svelte";
  import Source from "./Source.svelte";

  const { project, place }: { project: ProjectView; place: Place } = $props();
  const t = $derived(preferences.t);
  const file = $derived(place.file);

  /** Reads the tables of a server. The person can look at another file while it connects. */
  async function connect(input: ServerInput): Promise<void> {
    const isHere = (): boolean => place.file?.type === "server";
    try {
      const id = await readServer(input);
      if (isHere()) place.file = { type: "draft", id };
    } catch (error) {
      // The form shows its problem. Without the form, the problem needs another place.
      if (isHere()) throw error;
      workbench.aside = problemOf(error);
    }
  }
</script>

{#if file?.type === "draft"}
  {#key file.id}<Draft id={file.id} {project} {place} />{/key}
{:else if file?.type === "server"}
  <div class="flex h-full flex-col gap-2 overflow-y-auto px-6 pt-5 pb-6">
    <h1 class="text-xl leading-[1.625rem] font-semibold">{t.files.server}</h1>
    <ServerForm server={null} onconnect={connect} oncancel={() => (place.file = null)} />
  </div>
{:else if place.source !== null}
  <Source source={place.source} {project} {place} />
{:else}
  <p class="p-6 text-text-2">{t.files.none}</p>
{/if}
