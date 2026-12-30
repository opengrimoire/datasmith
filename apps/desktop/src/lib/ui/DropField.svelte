<!--
  @component
  The place for files: drop them on the window, or choose them.
-->
<script lang="ts">
  import { system } from "../api/system.ts";
  import { problemOf } from "../api/client.ts";
  import type { Problem } from "../api/generated/commands.ts";
  import { preferences } from "../settings/preferences.svelte.ts";
  import Trouble from "./Trouble.svelte";

  interface Props {
    /** Gets the places of the files. It can fail. */
    onfiles: (paths: string[]) => Promise<void>;
    /** True when there is a list below, and the field needs less space. */
    small?: boolean;
  }

  const { onfiles, small = false }: Props = $props();
  const t = $derived(preferences.t);

  let over = $state(false);
  let busy = $state(false);
  let problem = $state.raw<Problem | null>(null);

  async function take(paths: Promise<string[]> | string[]): Promise<void> {
    if (busy) return;
    busy = true;
    problem = null;
    try {
      const files = await paths;
      if (files.length > 0) await onfiles(files);
    } catch (error) {
      problem = problemOf(error);
    } finally {
      busy = false;
    }
  }

  async function choose(): Promise<string[]> {
    return (await system).chooseFiles();
  }

  async function chooseFolder(): Promise<string[]> {
    const folder = await (await system).chooseFolder();
    return folder === null ? [] : [folder];
  }

  $effect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void system
      .then((system) =>
        system.onDrop({ over: (isOver) => (over = isOver), drop: (paths) => void take(paths) }),
      )
      .then((end) => {
        if (gone) end();
        else stop = end;
      });
    return () => {
      gone = true;
      stop?.();
    };
  });
</script>

{#snippet action(label: string, ask: () => Promise<string[]>)}
  <button
    type="button"
    disabled={busy}
    onclick={() => void take(ask())}
    class={[
      "rounded-md font-semibold text-accent underline decoration-dotted underline-offset-4 hover:decoration-solid disabled:text-text-3",
      !small && "text-[0.9375rem]",
    ]}
  >
    {label}
  </button>
{/snippet}

<div
  class={[
    "flex flex-wrap items-center justify-center gap-x-1.5 gap-y-1 rounded-md border border-dashed px-4 transition-colors duration-120",
    small ? "min-h-16 py-3" : "min-h-52 content-center py-8",
    over ? "border-accent bg-hover" : "border-rule-strong",
  ]}
>
  <p class={small ? "" : "text-[0.9375rem]"}>{t.files.drop}</p>
  {@render action(t.files.choose, choose)}
  <span class="basis-full"></span>
  {@render action(t.files.chooseFolder, chooseFolder)}
</div>
{#if problem !== null}<Trouble {problem} onclose={() => (problem = null)} />{/if}
