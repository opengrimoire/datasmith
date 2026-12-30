<!--
  @component
  The three buttons of the window. The system draws no title bar, so the app has them, at the right on every system.
-->
<script lang="ts">
  import Minus from "@lucide/svelte/icons/minus";
  import Square from "@lucide/svelte/icons/square";
  import Copy from "@lucide/svelte/icons/copy";
  import X from "@lucide/svelte/icons/x";
  import { type Frame, system } from "../api/system.ts";
  import { preferences } from "../settings/preferences.svelte.ts";

  const t = $derived(preferences.t.common);
  let isMaximized = $state(false);

  /** Reads again whether the window fills the screen. A window that cannot say it stays as it was. */
  async function read(): Promise<void> {
    try {
      const { frame } = await system;
      isMaximized = await frame.isMaximized();
    } catch {
      // The buttons still work, and only the picture of the middle one can be old.
    }
  }

  /** Does one action of the frame. A window that refuses stays as it is, which the person sees. */
  async function act(action: (frame: Frame) => Promise<void>): Promise<void> {
    try {
      const { frame } = await system;
      await action(frame);
    } catch {
      // Nothing to add: the window did not change.
    }
    await read();
  }

  $effect(() => {
    void read();
  });

  const look =
    "inline-flex size-7 items-center justify-center rounded-md text-text-2 transition-colors duration-120 hover:bg-frame-hover hover:text-text";
</script>

<svelte:window onresize={() => void read()} />

<div class="flex shrink-0 items-center gap-0.5 pr-1.5 pl-2">
  <button
    type="button"
    tabindex="-1"
    aria-label={t.minimize}
    class={look}
    onclick={() => void act((frame) => frame.minimize())}
  >
    <Minus size="0.875rem" strokeWidth={1.5} aria-hidden="true" />
  </button>
  <button
    type="button"
    tabindex="-1"
    aria-label={isMaximized ? t.restore : t.maximize}
    class={look}
    onclick={() => void act((frame) => frame.toggle())}
  >
    {#if isMaximized}
      <Copy size="0.8125rem" strokeWidth={1.5} class="-scale-x-100" aria-hidden="true" />
    {:else}
      <Square size="0.75rem" strokeWidth={1.5} aria-hidden="true" />
    {/if}
  </button>
  <button
    type="button"
    tabindex="-1"
    aria-label={t.leave}
    class="inline-flex size-7 items-center justify-center rounded-md text-text-2 transition-colors duration-120 hover:bg-close hover:text-on-close"
    onclick={() => void act((frame) => frame.close())}
  >
    <X size="0.875rem" strokeWidth={1.5} aria-hidden="true" />
  </button>
</div>
