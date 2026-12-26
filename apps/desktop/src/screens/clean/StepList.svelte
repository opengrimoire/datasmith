<!--
  @component
  The steps that a person can add, with a search. It exists only while it is open.
-->
<script lang="ts">
  import { type Addition, STEP_KINDS } from "../../lib/project/input.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { type Anchor, floating, outside } from "../../lib/ui/floating.ts";
  import { holdFocus } from "../../lib/ui/focus.ts";
  import { plain } from "../../lib/ui/list.ts";

  interface Props {
    anchor: Anchor;
    /** True when the project has another table, whose rows can go below this one. */
    canUnite: boolean;
    onchoose: (kind: Addition) => void;
    onclose: () => void;
  }

  const { anchor, canUnite, onchoose, onclose }: Props = $props();

  const id = $props.id();
  const t = $derived(preferences.t);
  let surface = $state<HTMLElement>();
  let search = $state("");
  const shown = $derived.by(() => {
    const words = plain(search).split(/\s+/);
    const kinds: readonly Addition[] = canUnite ? [...STEP_KINDS, "unite"] : STEP_KINDS;
    return kinds.filter((kind) => {
      const text = plain(`${t.forms.names[kind]} ${t.forms.notes[kind]}`);
      return words.every((word) => text.includes(word));
    });
  });
  let wanted = $state(0);
  const active = $derived(Math.min(wanted, shown.length - 1));

  function choose(kind: Addition | undefined): void {
    if (kind === undefined) return;
    onchoose(kind);
    onclose();
  }

  /** The letters belong to the search, so only the arrows move in the list. */
  function pressed(event: KeyboardEvent): void {
    event.stopPropagation();
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step !== 0) wanted = (active + step + shown.length) % Math.max(shown.length, 1);
    else if (event.key === "Enter") choose(shown[active]);
    else if (event.key === "Escape" || event.key === "Tab") onclose();
    else return;
    event.preventDefault();
    surface?.querySelector(`[id="${id}-${String(active)}"]`)?.scrollIntoView({ block: "nearest" });
  }

  $effect(() => outside(() => [surface, anchor instanceof Element ? anchor : undefined], onclose));
</script>

<div
  bind:this={surface}
  {@attach floating(anchor, "bottom-start")}
  class="fixed m-0 flex w-80 flex-col overflow-hidden rounded-md border border-rule bg-raised text-text shadow-float"
>
  <input
    {@attach holdFocus}
    type="text"
    role="combobox"
    autocomplete="off"
    spellcheck="false"
    aria-label={t.forms.searchSteps}
    aria-expanded="true"
    aria-controls="{id}-list"
    aria-activedescendant={active >= 0 ? `${id}-${active}` : undefined}
    placeholder={t.forms.searchSteps}
    bind:value={search}
    oninput={() => (wanted = 0)}
    onkeydown={pressed}
    class="h-9 shrink-0 border-b border-rule bg-transparent px-3 placeholder:text-text-3 focus-visible:outline-none"
  />
  <div id="{id}-list" role="listbox" aria-label={t.forms.add} class="min-h-0 overflow-y-auto py-1">
    {#each shown as kind, index (kind)}
      <!-- The keyboard is handled by the search, which keeps the focus. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id="{id}-{index}"
        role="option"
        tabindex="-1"
        aria-selected={index === active}
        onclick={() => choose(kind)}
        onpointermove={() => (wanted = index)}
        class={["px-3 py-1.5", index === active && "bg-hover"]}
      >
        {t.forms.names[kind]}
        <span class="block text-[0.78125rem] leading-4 text-text-3">{t.forms.notes[kind]}</span>
      </div>
    {/each}
  </div>
  {#if shown.length === 0}<p class="px-3 pb-2 text-text-3">{t.common.nothingFound}</p>{/if}
</div>
