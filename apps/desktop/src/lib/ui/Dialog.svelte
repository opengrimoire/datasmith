<!--
  @component
  A question that must be answered first. It is rare: changes have undo, so they need no question.
-->
<script lang="ts">
  import type { Snippet } from "svelte";
  import WindowButtons from "../app/WindowButtons.svelte";

  interface Props {
    title: string;
    onclose: () => void;
    children: Snippet;
    /** The buttons, with the safe one first. */
    actions: Snippet;
  }

  const { title, onclose, children, actions }: Props = $props();
  const id = $props.id();

  function show(node: HTMLDialogElement): void {
    node.showModal();
  }
</script>

<dialog
  {@attach show}
  aria-labelledby="{id}-title"
  oncancel={(event) => {
    event.preventDefault();
    onclose();
  }}
  class="m-auto w-[30rem] max-w-[calc(100vw-2rem)] rounded-lg border border-rule bg-raised p-6 text-text shadow-float backdrop:bg-scrim"
>
  <!-- The question covers the title bar, so the window keeps a place to move it and its buttons. -->
  <div data-tauri-drag-region="deep" class="on-frame fixed inset-x-0 top-0 flex h-9 justify-end">
    <WindowButtons />
  </div>
  <h2 id="{id}-title" class="text-[0.9375rem] leading-[1.375rem] font-semibold">{title}</h2>
  <div class="mt-2 max-w-[68ch] text-text-2">{@render children()}</div>
  <div class="mt-6 flex justify-end gap-2">{@render actions()}</div>
</dialog>
