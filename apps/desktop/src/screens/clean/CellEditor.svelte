<!--
  @component
  Changes a value over its cell. Before it is saved, it says what the text becomes in this column.
-->
<script lang="ts">
  import { untrack } from "svelte";
  import { call } from "../../lib/api/client.ts";
  import type { ColumnHead, OpenedCell, PageCell, RepairInput } from "../../lib/api/generated/commands.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { show } from "../../lib/table/format.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import { type Anchor, floating, outside } from "../../lib/ui/floating.ts";
  import { holdFocus } from "../../lib/ui/focus.ts";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import TextArea from "../../lib/ui/TextArea.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { asWritten, inField } from "./lines.ts";

  interface Props {
    anchor: Anchor;
    table: string;
    column: ColumnHead;
    /** Reads the complete value, because a page has only the start of a long one. */
    open: () => Promise<OpenedCell>;
    /** Saves another value. It throws when it does not work, and the editor stays. */
    onsave: (repair: Pick<RepairInput, "from" | "stored" | "to">) => Promise<void>;
    onclose: () => void;
  }

  const { anchor, table, column, open, onsave, onclose }: Props = $props();

  /** Time without a key before the app tries the text, in milliseconds. */
  const PAUSE = 120;

  const t = $derived(preferences.t);
  let text = $state("");
  let surface = $state<HTMLElement>();
  let element = $state<HTMLTextAreaElement>();
  const opened = new Latest<OpenedCell>();
  const outcome = new Latest<PageCell>();
  const saving = new Attempt();
  const first = $derived(opened.value === null ? "" : inField(opened.value.text));
  const isChanged = $derived(opened.value !== null && text !== first);

  function read(): void {
    void opened.ask(open).then(() => {
      text = first;
    });
  }
  // The editor lives as long as one cell is open.
  untrack(read);

  $effect(() => {
    if (opened.value !== null) element?.select();
  });

  $effect(() => {
    if (opened.value === null) return;
    const input = { table, column: column.id, text };
    const timer = setTimeout(() => void outcome.ask(() => call("try_text", input)), PAUSE);
    return () => {
      clearTimeout(timer);
    };
  });

  // A press beside the editor does not lose what the person wrote.
  $effect(() =>
    outside(
      () => [surface],
      () => {
        if (!isChanged) onclose();
      },
    ),
  );

  async function save(): Promise<void> {
    const cell = opened.value;
    if (cell === null) return;
    if (!isChanged) {
      onclose();
      return;
    }
    const to = text === "" ? null : asWritten(text, cell.text);
    if (await saving.run(() => onsave({ from: cell.from, stored: cell.stored, to }))) onclose();
  }

  function pressed(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === "Escape") {
      onclose();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing && event.target === element) {
      event.preventDefault();
      void save();
    }
  }

  const said = $derived.by(() => {
    const value = outcome.value;
    if (value === null) return undefined;
    if (value.state?.startsWith("misfit") === true) return t.editor.misfit;
    if (value.text === null || value.state === "blank" || value.state === "emptied") return t.editor.missing;
    return t.editor.becomes(show(value.text, column.kind, preferences.marks, t.values));
  });
  const isMisfit = $derived(outcome.value?.state?.startsWith("misfit") === true);
</script>

<div
  bind:this={surface}
  {@attach floating(anchor, "bottom-start")}
  {@attach holdFocus}
  role="dialog"
  aria-label={t.clean.edit}
  tabindex="-1"
  onkeydown={pressed}
  class="fixed m-0 flex w-80 flex-col gap-2 overflow-y-auto rounded-lg border border-rule bg-raised p-3 text-text shadow-float focus-visible:outline-none"
>
  <TextArea
    label="{t.editor.label}, {column.name}"
    disabled={opened.value === null}
    bind:value={text}
    bind:element
    problem={isMisfit ? said : undefined}
    note={isMisfit ? undefined : said}
  />
  {#if opened.problem !== null}<Trouble problem={opened.problem} onretry={read} />{/if}
  {#if outcome.problem !== null}
    <Trouble
      problem={outcome.problem}
      onretry={() => void outcome.ask(() => call("try_text", { table, column: column.id, text }))}
    />
  {/if}
  {#if saving.problem !== null}<Trouble problem={saving.problem} onretry={() => void save()} />{/if}
  <p class="text-[0.78125rem] leading-4 text-text-2">{t.editor.every}</p>
  <div class="flex justify-end gap-2">
    <Button kind="quiet" onclick={onclose}>{t.common.cancel}</Button>
    <Button kind="main" disabled={opened.value === null || saving.busy} onclick={() => void save()}>
      {t.editor.save}
    </Button>
  </div>
</div>
