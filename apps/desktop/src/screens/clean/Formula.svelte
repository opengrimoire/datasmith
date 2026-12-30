<!--
  @component
  A formula, with the columns and the functions that a person can put into it. The place of a mistake is marked in the
  text.
-->
<script lang="ts">
  import { tick } from "svelte";
  import type { ColumnHead, StepInput } from "../../lib/api/generated/commands.ts";
  import type { StepForm } from "../../lib/project/form.svelte.ts";
  import { type Piece, type Span, nameOf, piecesFor, withPiece, wordAt } from "../../lib/project/formula.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { faultText } from "../../lib/text/problem.ts";
  import { plain } from "../../lib/ui/list.ts";

  interface Props {
    form: StepForm;
    input: Extract<StepInput, { type: "formula" }>;
    /** The columns before the step. */
    heads: readonly ColumnHead[];
  }

  const { form, input, heads }: Props = $props();

  type Typed = Event & { currentTarget: HTMLTextAreaElement };
  /** Mistakes that a formula has while a person still writes it. */
  const UNFINISHED: readonly string[] = ["empty", "missing", "open", "unfinished"];

  const id = $props.id();
  const t = $derived(preferences.t);
  let element = $state<HTMLTextAreaElement>();
  let list = $state<HTMLElement>();
  let cursor = $state(-1);
  let wanted = $state(0);

  const word = $derived(cursor < 0 ? null : wordAt(input.text, cursor));
  const pieces = $derived(piecesFor(word, heads, input.language));
  /** True while the person writes a name that is not a complete one. Then the keys choose in the list. */
  const isChoosing = $derived(
    word !== null &&
      pieces.length > 0 &&
      !heads.some((head) => !word.isColumn && plain(head.name) === plain(word.text)),
  );
  const active = $derived(isChoosing ? Math.min(wanted, pieces.length - 1) : -1);

  const fault = $derived(form.problem?.code === "formula" ? form.problem : null);
  /** The text that the mistake is about. A person can have written more since then. */
  const about = $derived(form.tried?.type === "formula" ? form.tried.text : "");
  const isPresent = $derived(fault !== null && form.tried === form.input);
  const isUnfinished = $derived(fault !== null && UNFINISHED.includes(fault.why.type));
  /** A name that the person still writes is not a mistake yet. */
  const isQuiet = $derived(isChoosing && fault?.to === word?.to);
  /** The marked part. It has a width also when something is missing between two signs. */
  const mark = $derived.by((): Span | null => {
    if (fault === null || !isPresent || isQuiet || isUnfinished) return null;
    return { from: fault.from, to: Math.max(fault.to, fault.from + 1) };
  });

  // A click on the header of a column puts it into the formula.
  $effect(() => {
    form.insert = (column) => {
      const head = heads.find((one) => one.id === column);
      if (head !== undefined) void put({ type: "column", id: head.id, name: head.name });
    };
    return () => (form.insert = null);
  });
  $effect(() => {
    if (form.step !== null) return;
    element?.focus();
    element?.setSelectionRange(element.value.length, element.value.length);
  });

  /** What a column is in a formula. A column that nobody decided about is a text there. */
  function kindOf(column: string): string {
    const type = heads.find((head) => head.id === column)?.kind.type ?? "raw";
    return t.kinds[type === "raw" ? "text" : type];
  }

  function look(): void {
    const next = element?.selectionStart ?? -1;
    if (next !== cursor) wanted = 0;
    cursor = next;
  }

  /** Puts a part where the person writes. It takes the place of a name that starts the same way. */
  async function put(piece: Piece): Promise<void> {
    const [from, to] = [
      element?.selectionStart ?? input.text.length,
      element?.selectionEnd ?? input.text.length,
    ];
    const isSame =
      from === to && word !== null && plain(nameOf(piece, input.language)).includes(plain(word.text));
    const next = withPiece(input.text, isSame ? word : { from, to }, piece, input.language);
    form.change({ ...input, text: next.text });
    await tick();
    element?.focus();
    element?.setSelectionRange(next.cursor, next.cursor);
    look();
  }

  function pressed(event: KeyboardEvent): void {
    if (event.isComposing) return;
    const piece = pieces[active];
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (piece !== undefined && step !== 0) {
      wanted = (active + step + pieces.length) % pieces.length;
      list?.querySelector(`[id="${id}-${String(wanted)}"]`)?.scrollIntoView({ block: "nearest" });
    } else if (piece !== undefined && !event.shiftKey && (event.key === "Enter" || event.key === "Tab")) {
      void put(piece);
    } else if (event.key === "Enter" && !event.shiftKey) element?.form?.requestSubmit();
    else return;
    event.preventDefault();
  }
</script>

<div class="flex min-w-0 flex-col gap-1">
  <label for="{id}-text" class="text-text-2">{t.formula.label}</label>
  <!-- The text below the field has the same letters at the same places. It gives the field its height and the mark. -->
  <div
    class={[
      "relative rounded-md border bg-raised font-mono text-[0.8125rem] leading-5 transition-colors duration-120 focus-within:border-accent",
      mark === null ? "border-rule-strong" : "border-problem",
    ]}
  >
    <div
      aria-hidden="true"
      class="min-h-[4.375rem] px-2 py-[0.3125rem] wrap-break-word whitespace-pre-wrap text-transparent"
    >
      {#if mark === null}{`${input.text} `}{:else}{input.text.slice(0, mark.from)}<span
          class="underline decoration-problem decoration-2 underline-offset-3"
          data-mark
        >
          {input.text.slice(mark.from, mark.to) || " "}
        </span>{`${input.text.slice(mark.to)} `}{/if}
    </div>
    <textarea
      id="{id}-text"
      autocomplete="off"
      spellcheck="false"
      placeholder={t.formula.placeholder}
      value={input.text}
      bind:this={element}
      oninput={(event: Typed) => {
        form.change({ ...input, text: event.currentTarget.value });
        wanted = 0;
        cursor = event.currentTarget.selectionStart;
      }}
      onkeydown={pressed}
      onkeyup={look}
      onclick={look}
      onfocus={look}
      aria-autocomplete="list"
      aria-controls="{id}-list"
      aria-activedescendant={active < 0 ? undefined : `${id}-${active}`}
      aria-invalid={mark === null ? undefined : "true"}
      aria-describedby="{id}-below"
      class="absolute inset-0 size-full resize-none overflow-hidden bg-transparent px-2 py-[0.3125rem] wrap-break-word whitespace-pre-wrap text-text placeholder:text-text-3 focus-visible:outline-none"
    ></textarea>
  </div>
  <p
    id="{id}-below"
    aria-live="polite"
    class={["text-[0.78125rem] leading-4", mark === null ? "text-text-3" : "text-problem"]}
  >
    {fault === null || isQuiet ? t.formula.signs : faultText(t, fault.why, about.slice(fault.from, fault.to))}
  </p>
</div>

<div class="flex min-w-0 flex-col gap-1">
  <span id="{id}-pieces" class="text-text-2">{t.formula.pieces}</span>
  <div
    bind:this={list}
    id="{id}-list"
    role="listbox"
    aria-labelledby="{id}-pieces"
    tabindex="-1"
    class="-mx-1 max-h-60 overflow-y-auto"
  >
    {#each pieces as piece, index (piece.type === "column" ? piece.id : piece.name)}
      <!-- The keyboard is handled by the field, which keeps the focus. -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id="{id}-{index}"
        role="option"
        tabindex="-1"
        aria-selected={index === active}
        onclick={() => void put(piece)}
        class={["cursor-default rounded-md px-1 py-1 hover:bg-hover", index === active && "bg-hover"]}
      >
        {#if piece.type === "column"}
          <span class="flex items-baseline justify-between gap-2">
            <span class="min-w-0 truncate" title={piece.name}>{piece.name}</span>
            <span class="shrink-0 text-[0.78125rem] text-text-3">
              {kindOf(piece.id)}
            </span>
          </span>
        {:else}
          {const help = $derived(t.formula.functions[piece.name])}
          <span class="font-mono text-[0.8125rem] wrap-break-word">
            {nameOf(piece, input.language)}<span class="text-text-3">({help.of})</span>
          </span>
          <span class="block text-[0.78125rem] leading-4 text-text-3">{help.note}</span>
        {/if}
      </div>
    {:else}
      <p class="px-1 text-text-3">{t.common.nothingFound}</p>
    {/each}
  </div>
</div>
