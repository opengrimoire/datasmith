<!--
  @component
  The licenses of the packages inside the app, shown when a person asks for them.
-->
<script lang="ts">
  import { call } from "../api/client.ts";
  import { Attempt } from "../ui/attempt.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Trouble from "../ui/Trouble.svelte";
  import { preferences } from "./preferences.svelte.ts";

  const texts = $derived(preferences.t.settings.licenses);
  const loading = new Attempt();
  /** `undefined` until a person asks, `null` when this program has no file with them. */
  let text = $state<string | null | undefined>(undefined);

  function load(): void {
    void loading.run(async () => {
      text = (await call("licenses", {})).text;
    });
  }
</script>

<section class="col-span-2 flex flex-col gap-3 border-t border-rule pt-4">
  <h3 class="font-semibold text-text">{texts.title}</h3>
  {#if loading.problem !== null}
    <Trouble problem={loading.problem} onretry={load} />
  {:else if text === undefined}
    <div><Button onclick={load} disabled={loading.busy}>{texts.show}</Button></div>
  {:else if text === null}
    <p class="text-text-2">{texts.none}</p>
  {:else}
    <!-- The area scrolls, so the keyboard must be able to reach it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="max-h-64 overflow-auto rounded-md border border-rule p-3"
      role="region"
      aria-label={texts.title}
      tabindex="0"
    >
      <pre class="text-xs break-words whitespace-pre-wrap text-text">{text}</pre>
    </div>
  {/if}
</section>
