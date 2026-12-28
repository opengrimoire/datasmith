<!--
  @component
  The first two questions of a copy: its name and who receives it.
-->
<script lang="ts">
  import type { ReceiverName } from "../../lib/api/generated/commands.ts";
  import type { Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import Select from "../../lib/ui/Select.svelte";

  interface Props {
    protection: Protection;
    /** True when the project has no copy, so there is nothing to go back to. */
    isFirst: boolean;
  }

  const { protection, isFirst }: Props = $props();

  const RECEIVERS: readonly ReceiverName[] = ["organization", "team", "everybody"];
  const t = $derived(preferences.t);
  const receivers = $derived(RECEIVERS.map((value) => ({ value, ...t.protect.receivers[value] })));
  let name = $state("");
  let receiver = $state<ReceiverName>("organization");

  function make(event: SubmitEvent): void {
    event.preventDefault();
    if (name.trim() !== "") void protection.add(name.trim(), receiver);
  }
</script>

<form class="flex max-w-lg flex-col gap-4 px-6 pt-5" onsubmit={make}>
  <h1 class="text-xl leading-[1.625rem] font-semibold">{isFirst ? t.protect.firstTitle : t.protect.add}</h1>
  {#if isFirst}<p class="max-w-prose">{t.protect.first}</p>{/if}
  <Field label={t.protect.name} bind:value={name} />
  <Select
    label={t.protect.receives}
    value={receiver}
    options={receivers}
    onchange={(chosen: ReceiverName) => (receiver = chosen)}
  />
  <div class="flex gap-2">
    <Button kind="main" type="submit" disabled={name.trim() === ""}>{t.protect.make}</Button>
    {#if !isFirst}<Button onclick={() => (protection.isNew = false)}>{t.common.cancel}</Button>{/if}
  </div>
</form>
