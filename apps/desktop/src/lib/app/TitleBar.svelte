<!--
  @component
  The bar at the top of the window. It moves the window when the person drags its free room, and a double click fills
  the screen. Its controls keep their own clicks.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import WindowButtons from "./WindowButtons.svelte";

  interface Props {
    /** What the screen puts in the bar, before the buttons of the window. */
    children?: Snippet;
  }

  const { children }: Props = $props();
</script>

<header data-tauri-drag-region="deep" class="on-frame flex h-9 shrink-0 items-stretch bg-frame select-none">
  <div class="flex min-w-0 flex-1 items-stretch">{@render children?.()}</div>
  <WindowButtons />
</header>
