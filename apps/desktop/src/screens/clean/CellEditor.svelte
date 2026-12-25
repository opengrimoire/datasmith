<!--
  @component
  Changes a value over its cell. Before it is saved, it says what the text becomes in this column.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type { ColumnHead, PageCell } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { show } from "../../lib/table/format.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { type Anchor, floating, outside } from "../../lib/ui/floating.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";

  interface Props {
    anchor: Anchor;
    table: string;
    column: ColumnHead;
    cell: PageCell;
    /** Reads the complete text, because a page has only the start of a long one. */
    read: () => Promise<string>;
    onsave: (text: string | null) => void;
    onclose: () => void;
  }

  const { anchor, table, column, cell, read, onsave, onclose }: Props = $props();

  /** The longest text of a cell in a page. */
  const CUT = 300;
  /** Time without a key before the app tries the text, in milliseconds. */
  const PAUSE = 120;

  const t = $derived(preferences.t);
  // The editor lives as long as one cell is open, so the first text is the one to change.
  // svelte-ignore state_referenced_locally
  let text = $state(cell.text ?? "");
  // svelte-ignore state_referenced_locally
  let isWhole = $state(text.length < CUT);
  let surface = $state<HTMLElement>();
  let element = $state<HTMLInputElement>();
  const whole = new Latest<string>();
  const outcome = new Latest<PageCell>();

  $effect(() => {
    if (!isWhole) {
      void whole.ask(read).then(() => {
        if (whole.value === null) return;
        text = unquoted(whole.value);
        isWhole = true;
      });
    }
  });

  $effect(() => {
    if (isWhole) element?.select();
  });

  $effect(() => {
    const input = { table, column: column.id, text };
    const timer = setTimeout(() => void outcome.ask(() => call("try_text", input)), PAUSE);
    return () => {
      clearTimeout(timer);
    };
  });

  $effect(() => outside(() => [surface], onclose));

  /** A copied cell with a line break or a quote stands in quotes. */
  function unquoted(copied: string): string {
    return copied.startsWith('"') && copied.endsWith('"') && copied.length > 1
      ? copied.slice(1, -1).replaceAll('""', '"')
      : copied;
  }

  function save(): void {
    if (!isWhole) return;
    // The place of the cell is gone when the editor closes.
    if (text !== (whole.value ?? cell.text ?? "")) onsave(text === "" ? null : text);
    onclose();
  }

  function pressed(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === "Enter") save();
    else if (event.key === "Escape") onclose();
  }

  const said = $derived.by(() => {
    const value = outcome.value;
    if (value === null) return undefined;
    if (value.state.startsWith("misfit")) return t.editor.misfit;
    if (value.text === null || value.state === "blank" || value.state === "emptied") return t.editor.missing;
    return t.editor.becomes(show(value.text, column.kind, preferences.marks, t.values));
  });
  const isMisfit = $derived(outcome.value?.state.startsWith("misfit") === true);
</script>

<div
  bind:this={surface}
  {@attach floating(anchor, "bottom-start")}
  role="dialog"
  aria-label={t.clean.edit}
  tabindex="-1"
  onkeydown={pressed}
  class="fixed m-0 flex w-80 flex-col gap-2 rounded-md border border-rule bg-raised p-3 text-text shadow-float"
>
  <Field
    label="{t.editor.label}, {column.name}"
    data
    disabled={!isWhole}
    bind:value={text}
    bind:element
    problem={isMisfit ? said : undefined}
    note={isMisfit ? undefined : said}
  />
  {#if whole.problem !== null}<Trouble problem={whole.problem} />{/if}
  <p class="text-[0.78125rem] leading-4 text-text-2">{t.editor.every}</p>
  <div class="flex justify-end gap-2">
    <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
    <Button kind="main" disabled={!isWhole} onclick={save}>{t.editor.save}</Button>
  </div>
</div>
