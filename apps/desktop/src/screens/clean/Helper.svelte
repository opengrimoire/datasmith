<!--
  @component
  A request to a language model about one table. The person reads the exact text before it leaves, and the answer can
  only become steps that open one after the other, as their own steps do.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type {
    HelperAnswerView,
    HelperTextView,
    HelperWay,
    TableView,
  } from "../../lib/api/generated/commands.ts";
  import { helper } from "../../lib/project/helper.svelte.ts";
  import { receiver } from "../../lib/project/helper.ts";
  import type { Place } from "../../lib/project/place.svelte.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Check from "../../lib/ui/Check.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import TextArea from "../../lib/ui/TextArea.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";

  interface Props {
    table: TableView;
    place: Place;
    onclose: () => void;
  }

  const { table, place, onclose }: Props = $props();

  /** The most letters of a request and of a pasted answer, as the app accepts them. */
  const MOST_WORDS = 2000;
  const MOST_ANSWER = 20000;

  const t = $derived(preferences.t);
  const texts = $derived(t.helper);
  const id = $props.id();
  const off: HelperWay = { type: "off" };
  const way = $derived(helper.view?.way ?? off);
  const host = $derived(receiver(way));

  let words = $state("");
  let names = $state(true);
  let pasted = $state("");
  /** What a try to copy a text did. A window can refuse, and then the person selects the text. */
  let copy = $state.raw<{ text: string; worked: boolean } | null>(null);
  /** An answer, with the request that it belongs to. */
  let got = $state.raw<{ request: string; view: HelperAnswerView } | null>(null);
  const asking = new Attempt();
  const request = $derived(JSON.stringify([words, names, pasted]));
  const answer = $derived(got?.request === request ? got.view : null);

  /** The text for the present request. An older one is never sent. */
  const written = new Latest<{ words: string; names: boolean; view: HelperTextView }>();
  $effect(() => {
    // The app reads the table in its own time.
    dependOn(workbench.project?.status.changes);
    write();
  });

  function write(): void {
    const asked = { table: table.id, words, names };
    void written.ask(async () => ({
      words: asked.words,
      names: asked.names,
      view: await call("helper_text", asked),
    }));
  }
  const view = $derived(
    written.value?.words === words && written.value.names === names && written.value.view.ready
      ? written.value.view
      : null,
  );
  const revision = $derived(workbench.project?.status.revision);
  const canAsk = $derived(view !== null && revision !== undefined && words.trim() !== "" && !asking.busy);

  const copied = $derived(copy !== null && copy.text === view?.text ? copy.worked : null);

  function send(): void {
    if (view === null || revision === undefined) return;
    const input = { revision, table: table.id, words, names, shown: view.text };
    const asked = request;
    void asking.run(async () => {
      got = { request: asked, view: await call("ask_helper", input) };
    });
  }

  function read(): void {
    if (revision === undefined) return;
    const input = { revision, table: table.id, words, answer: pasted };
    const asked = request;
    void asking.run(async () => {
      got = { request: asked, view: await call("read_helper_answer", input) };
    });
  }

  function copyText(): void {
    const text = view?.text;
    if (text === undefined) return;
    navigator.clipboard.writeText(text).then(
      () => (copy = { text, worked: true }),
      () => (copy = { text, worked: false }),
    );
  }

  function look(): void {
    const project = workbench.project;
    if (answer === null || project === null || revision === undefined) return;
    // The answer on the screen is always the one for the words on the screen.
    const proposed = { project: project.key, table: table.id, words, steps: answer.steps };
    void asking.run(async () => {
      helper.propose(proposed);
      await helper.openNext(place, revision);
      onclose();
    });
  }
</script>

<Dialog title={texts.open} {onclose}>
  <div class="flex flex-col gap-3 pt-2 text-text">
    <TextArea label={texts.words} prose most={MOST_WORDS} bind:value={words} />
    <Check checked={names} onchange={(checked: boolean) => (names = checked)}>{texts.names}</Check>
    <section class="flex flex-col gap-1" aria-live="polite">
      <h3 id="{id}-text" class="text-text-2">{texts.text}</h3>
      {#if written.problem !== null}
        <Trouble problem={written.problem} onretry={write} />
      {:else if view === null}
        <p class="text-text-2">{texts.reading}</p>
      {:else}
        <textarea
          readonly
          rows="9"
          aria-labelledby="{id}-text"
          class="w-full resize-none rounded-md border border-rule bg-surface p-2 font-mono text-[0.8125rem] leading-5 text-text"
          value={view.text}></textarea>
        <p class="text-text-2">
          {way.type === "paste"
            ? texts.pasteNote
            : way.type === "program"
              ? texts.programNote
              : texts.textNote}
        </p>
        {#if view.hidden > 0}<p class="text-text-2">{texts.hidden(view.hidden)}</p>{/if}
        {#if view.leftOut > 0}<p class="text-text-2">{texts.leftOut(view.leftOut)}</p>{/if}
      {/if}
    </section>
    {#if way.type === "paste"}
      <div class="flex flex-wrap items-center gap-2">
        <Button disabled={view === null} onclick={copyText}>{texts.copy}</Button>
        <span class="text-text-2" role="status">
          {copied === null ? "" : copied ? texts.copied : texts.notCopied}
        </span>
      </div>
      <TextArea label={texts.answer} most={MOST_ANSWER} bind:value={pasted} />
    {/if}
    <p class="text-text-2">{texts.notMeasured}</p>
    <div role="status" class="flex flex-col gap-1">
      {#if asking.busy && way.type !== "paste"}
        <p class="text-text-2">{texts.sending}</p>
      {:else if asking.problem !== null}
        <Trouble problem={asking.problem} onclose={() => (asking.problem = null)} />
      {:else if answer !== null && answer.refused !== null}
        <p class="text-danger">{texts.refusals[answer.refused]}</p>
      {:else if answer !== null}
        <p>{answer.steps.length === 0 ? texts.none : texts.proposed(answer.steps.length)}</p>
      {/if}
    </div>
  </div>
  {#snippet actions()}
    <Button onclick={onclose}>{t.common.cancel}</Button>
    {#if answer !== null && answer.refused === null && answer.steps.length > 0}
      <Button kind="main" disabled={asking.busy} onclick={look}>{texts.look}</Button>
    {:else if way.type === "paste"}
      <Button kind="main" disabled={!canAsk || pasted.trim() === ""} onclick={read}>{texts.read}</Button>
    {:else if host !== null}
      <Button kind="main" disabled={!canAsk} onclick={send}>{texts.send(host)}</Button>
    {/if}
  {/snippet}
</Dialog>
