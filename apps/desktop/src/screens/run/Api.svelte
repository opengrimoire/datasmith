<!--
  @component
  The local API of the folder: its address, a token that is visible one time, and one example.
-->
<script lang="ts">
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import type { Without } from "./without.svelte.ts";

  const { without }: { without: Without } = $props();

  /** What stands in the example while no token is visible. */
  const TOKEN_PLACE = "ds_…";

  const words = $derived(preferences.t.run.without.api);
  const view = $derived(without.api);
  const busy = $derived(without.action.busy);
  const served = $derived.by(() => {
    const serves = view?.serves ?? null;
    if (serves === null) return null;
    return serves.type === "original" ? words.original : words.copy(serves.name);
  });
  const example = $derived(
    `curl -H "Authorization: Bearer ${without.token ?? TOKEN_PLACE}" ${view?.address ?? ""}/tables`,
  );

  /** What a try to copy the token did. A window can refuse, and then the person selects the text. */
  let copied = $state<"no" | "yes" | "refused">("no");

  function copy(): void {
    if (without.token === null) return;
    navigator.clipboard.writeText(without.token).then(
      () => (copied = "yes"),
      () => (copied = "refused"),
    );
  }

  function hide(): void {
    without.token = null;
    copied = "no";
  }
</script>

{#if view?.address != null}
  <section class="flex max-w-3xl flex-col gap-2">
    <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{words.title}</h2>
    {#if view.problem !== null}<p class="text-problem" role="alert">{view.problem}</p>{/if}
    {#if served !== null}<p class="break-words text-text-2">{words.about(served)}</p>{/if}
    <dl class="grid grid-cols-[minmax(10rem,auto)_1fr] gap-x-6 gap-y-1">
      <dt class="text-text-2">{words.address}</dt>
      <dd class="font-mono break-all select-all">{view.address}</dd>
      <dt class="text-text-2">{words.start}</dt>
      <dd class="font-mono break-all select-all">{view.command}</dd>
      <dt class="text-text-2">{words.example}</dt>
      <dd class="font-mono break-all select-all">{example}</dd>
    </dl>
    <p class={view.tokens === 0 ? "" : "text-text-2"}>{words.tokens(view.tokens)}</p>

    {#if without.token !== null}
      <div class="flex flex-col gap-1 border-l-2 border-accent pl-3">
        <p>{words.once}</p>
        <p class="font-mono break-all select-all" data-token>{without.token}</p>
        <div class="flex flex-wrap items-center gap-2">
          <Button onclick={copy}>{words.copyToken}</Button>
          <Button kind="quiet" onclick={hide}>{words.hide}</Button>
          {#if copied === "yes"}<p class="text-text-2" role="status">{words.copied}</p>{/if}
          {#if copied === "refused"}<p class="text-problem" role="alert">{words.notCopied}</p>{/if}
        </div>
      </div>
    {/if}

    <div class="flex flex-wrap items-center gap-2">
      <Button disabled={busy} onclick={() => void without.newToken("read")}>{words.newRead}</Button>
      <Button disabled={busy} onclick={() => void without.newToken("run")}>{words.newRun}</Button>
      {#if view.tokens > 0}
        <Button kind="danger" disabled={busy} onclick={() => void without.removeTokens()}>
          {words.removeAll}
        </Button>
      {/if}
    </div>
  </section>
{/if}
