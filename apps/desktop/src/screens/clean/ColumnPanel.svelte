<!--
  @component
  One column: its name and type, the values that fit, why it is read in this way, and what the app asks.
-->
<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { SvelteMap } from "svelte/reactivity";
  import { call } from "../../lib/api/client.ts";
  import type {
    CellKind,
    ColumnAsk,
    ColumnDetail,
    Mark,
    Misfits,
    Reading,
    TableView,
  } from "../../lib/api/generated/commands.ts";
  import Meaning from "../../lib/project/Meaning.svelte";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { formatsText } from "../../lib/text/step.ts";
  import Button from "../../lib/ui/Button.svelte";
  import { dependOn } from "../../lib/ui/depend.ts";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import Panel from "../../lib/ui/Panel.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import SendField from "../../lib/ui/SendField.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { Latest } from "../../lib/ui/latest.svelte.ts";
  import { type Order, ORDERS, orderOf, withFirstYear, withOrder } from "./readings.ts";

  interface Props {
    table: TableView;
    column: string;
    /** Changes of the project. After each one, the details are asked for again. */
    changes: number;
    onfilter: (column: string, kind: CellKind) => void;
    onclose: () => void;
  }

  const { table, column, changes, onfilter, onclose }: Props = $props();

  const MARKS: readonly Mark[] = ["point", "comma"];
  /** How a number looks with each decimal mark. It is the same in every language. */
  const EXAMPLES: Record<"integer" | "decimal", Record<Mark, string>> = {
    integer: { point: "1,234", comma: "1.234" },
    decimal: { point: "1,234.50", comma: "1.234,50" },
  };
  const MISFITS: readonly Misfits[] = ["setAside", "empty", "stop"];
  const CELLS: readonly CellKind[] = ["fits", "doesNotFit", "missing"];
  const MOST_SCALE = 18;
  /** The first and the last year that can start a century of two digits. */
  const FIRST_YEARS = [1000, 9000] as const;

  const t = $derived(preferences.t);
  const answer = new Latest<ColumnDetail>();
  const detail = $derived(answer.value);
  const view = $derived(table.columns.find((one) => one.id === column));
  const strip = $derived(view?.strip ?? null);
  const shown = $derived(detail?.shown ?? null);
  /** What the person chose last, until the details have it. A quick second choice starts from here. */
  let chosenType = $state.raw<{ to: Reading; misfits: Misfits } | null>(null);
  let chosenWords = $state.raw<string[] | null>(null);
  const reading = $derived<Reading>(chosenType?.to ?? detail?.typeStep?.to ?? { type: "text" });
  const misfits = $derived(chosenType?.misfits ?? detail?.typeStep?.misfits ?? "setAside");
  const order = $derived(orderOf(reading));
  const scale = $derived(reading.type === "decimal" ? reading.scale : null);
  const words = $derived(chosenWords ?? detail?.missingStep?.words ?? []);

  type WordAsk = Extract<ColumnAsk, { type: "missingWord" }>;
  const isWordAsk = (ask: ColumnAsk): ask is WordAsk => ask.type === "missingWord";
  const wordAsks = $derived(detail?.missingStep?.open === true ? (shown?.asks.filter(isWordAsk) ?? []) : []);
  /** What the column had when a question was answered. After an undo it is another value, so the question comes back. */
  const typeAnswers = new SvelteMap<ColumnAsk["type"], string>();
  const typeAsks = $derived(
    detail?.typeStep?.open === true
      ? (shown?.asks.flatMap((ask) => (isWordAsk(ask) || isAnswered(ask) ? [] : (present(ask) ?? []))) ?? [])
      : [],
  );
  /** A decision about one word also closes the others, so all of them are sent together. */
  const wordAnswers = new SvelteMap<string, boolean>();

  $effect(() => {
    dependOn(changes);
    void ask();
  });

  function ask(): Promise<void> {
    const input = { table: table.id, column };
    return answer.ask(() => call("column", input));
  }

  /** The question was made for the file, and repairs change how many values do not fit. */
  function present(ask: ColumnAsk): ColumnAsk | null {
    if (ask.type !== "misfits" || strip === null) return ask;
    return strip.doesNotFit === 0 ? null : { ...ask, rows: strip.doesNotFit };
  }

  /** The part of a type that a question is about. */
  function part(ask: ColumnAsk["type"], of: Reading, then: Misfits): string {
    if (ask === "dateOrder") return orderOf(of) ?? "";
    if (ask === "decimalMark") return "mark" in of ? of.mark : "";
    if (ask === "century") return "shortYears" in of ? String(of.shortYears) : "";
    return ask === "misfits" ? then : "";
  }

  function isAnswered(ask: ColumnAsk): boolean {
    return typeAnswers.get(ask.type) === part(ask.type, reading, misfits);
  }

  /** Changes a part of the type. The questions about the other parts stay open. */
  async function setPart(
    answers: ColumnAsk["type"] | null,
    to: Reading,
    then: Misfits = misfits,
  ): Promise<boolean> {
    const settles = typeAsks.every((ask) => ask.type === answers);
    if (answers !== null) typeAnswers.set(answers, part(answers, to, then));
    const isDone = await setType(to, then, settles);
    if (!isDone && answers !== null) typeAnswers.delete(answers);
    return isDone;
  }

  async function setType(to: Reading, then: Misfits = misfits, settles = true): Promise<boolean> {
    const mine = { to, misfits: then };
    chosenType = mine;
    const isDone = await workbench.change({ type: "setType", table: table.id, column, ...mine, settles });
    await ask();
    if (chosenType === mine) chosenType = null;
    return isDone;
  }

  function chooseKind(kind: Reading["type"]): void {
    const choice = shown?.choices.find((one) => one.type === kind);
    if (choice !== undefined) void setType(choice);
  }

  function accept(step: string): void {
    if (detail === null) return;
    void workbench.change({ type: "accept", table: detail.home, step });
  }

  async function setWords(words: string[]): Promise<boolean> {
    chosenWords = words;
    const isDone = await workbench.change({ type: "setMissing", table: table.id, column, words });
    await ask();
    if (chosenWords === words) chosenWords = null;
    return isDone;
  }

  async function answerWord(word: string, isMissing: boolean): Promise<void> {
    wordAnswers.set(word, isMissing);
    if (wordAsks.some((ask) => !wordAnswers.has(ask.word))) return;
    const others = words.filter((known) => !wordAnswers.has(known));
    const missing = wordAsks.map((ask) => ask.word).filter((word) => wordAnswers.get(word) === true);
    if (await setWords([...others, ...missing])) wordAnswers.clear();
  }

  async function addWord(word: string): Promise<boolean> {
    return word === "" || words.includes(word) || setWords([...words, word]);
  }

  function dropWord(word: string, event: MouseEvent): void {
    // The button goes away, so the keyboard goes on in the field above it.
    const button = event.currentTarget;
    if (button instanceof HTMLElement) button.closest("section")?.querySelector("input")?.focus();
    void setWords(words.filter((one) => one !== word));
  }

  async function rename(name: string): Promise<boolean> {
    return name === "" || workbench.change({ type: "renameColumn", table: table.id, column, name });
  }

  /** A text that is not a possible year goes away, and the field shows the present one. */
  async function setFirstYear(text: string): Promise<boolean> {
    const first = Number(text);
    const isYear = Number.isInteger(first) && first >= FIRST_YEARS[0] && first <= FIRST_YEARS[1];
    return !isYear || setPart("century", withFirstYear(reading, first));
  }

  /** Why the column is read in this way. The types of the messages are the same as the types of the texts. */
  function said<Item extends { type: string }>(
    texts: { [Name in Item["type"]]: (item: Extract<Item, { type: Name }>) => string },
    item: Item,
  ): string {
    const text = texts[item.type as Item["type"]] as (item: Item) => string;
    return text(item);
  }

  const kinds = $derived(
    (shown?.choices ?? [reading]).map(({ type }) => ({ value: type, label: t.kinds[type] })),
  );
</script>

<Panel title={view?.name ?? ""} {onclose}>
  {#if answer.problem !== null}
    <Trouble problem={answer.problem} onretry={() => void ask()} />
  {:else if detail !== null && view !== undefined}
    <div class="flex flex-col gap-5 pb-4">
      {#if wordAsks.length > 0 || typeAsks.length > 0 || detail.typeStep?.open === true}
        <section class="flex flex-col gap-3 border-l-2 border-problem pl-3">
          {#each wordAsks as ask (ask.word)}
            <div class="flex flex-col items-start gap-1.5">
              <p>{t.asks.missingWord(ask)}</p>
              <div class="flex flex-wrap gap-1">
                <Button
                  aria-pressed={wordAnswers.get(ask.word) === true}
                  onclick={() => void answerWord(ask.word, true)}
                >
                  {t.column.isMissing}
                </Button>
                <Button
                  aria-pressed={wordAnswers.get(ask.word) === false}
                  onclick={() => void answerWord(ask.word, false)}
                >
                  {t.column.noWord}
                </Button>
              </div>
            </div>
          {/each}
          {#if detail.typeStep?.open === true}
            {const step = $derived(detail.typeStep.id)}
            <div class="flex flex-col items-start gap-1.5">
              {#each typeAsks as ask (ask.type)}
                <p>{said(t.asks, ask)}</p>
              {:else}
                <p>{t.column.check}</p>
              {/each}
              {#if order !== null && typeAsks.some((ask) => ask.type === "dateOrder")}
                <div class="flex flex-wrap gap-1">
                  {#each ORDERS as one (one)}
                    <Button onclick={() => void setPart("dateOrder", withOrder(reading, one))}>
                      {t.formats[one]}
                    </Button>
                  {/each}
                </div>
              {:else if "mark" in reading && typeAsks.some((ask) => ask.type === "decimalMark")}
                {const now = $derived(reading)}
                <div class="flex flex-wrap gap-1">
                  {#each MARKS as mark (mark)}
                    <Button onclick={() => void setPart("decimalMark", { ...now, mark })}>
                      {t.column.markExample[mark]}
                    </Button>
                  {/each}
                </div>
              {:else}
                <Button onclick={() => accept(step)}>{t.column.confirm}</Button>
              {/if}
            </div>
          {/if}
        </section>
      {/if}

      <section class="flex flex-col gap-3">
        <SendField label={t.column.name} value={view.name} onsend={rename} />
        <Select
          label={t.column.type}
          value={reading.type}
          options={kinds}
          disabled={shown === null}
          onchange={chooseKind}
        />
        {#if order !== null}
          <Select
            label={t.column.order}
            value={order}
            options={ORDERS.map((value) => ({ value, label: t.formats[value] }))}
            onchange={(value: Order) => void setPart("dateOrder", withOrder(reading, value))}
          />
        {:else if "formats" in reading}
          <p class="text-text-2">{t.column.written(formatsText(t, reading.formats))}</p>
        {/if}
        {#if "shortYears" in reading && reading.shortYears !== null}
          {const years = $derived(reading.shortYears)}
          <SendField
            label={t.column.firstYear}
            inputmode="numeric"
            value={String(years[0])}
            note={t.column.years(years[0], years[1])}
            onsend={setFirstYear}
          />
        {/if}
        {#if "mark" in reading}
          {const now = $derived(reading)}
          <Select
            label={t.column.mark}
            value={now.mark}
            options={MARKS.map((value) => ({ value, label: EXAMPLES[now.type][value] }))}
            onchange={(mark: Mark) => void setPart("decimalMark", { ...now, mark })}
          />
          {#if now.type === "decimal" && scale !== null}
            <Select
              label={t.column.scale}
              value={scale}
              options={Array.from({ length: MOST_SCALE + 1 }, (_, value) => ({
                value,
                label: preferences.count(value),
              }))}
              onchange={(scale: number) => void setPart(null, { ...now, scale })}
            />
          {/if}
        {/if}
        {#if shown !== null && shown.evidence !== null}
          <p class="text-text-2">{said(t.evidence, shown.evidence)}</p>
        {/if}
      </section>

      {#if strip !== null}
        <ul class="border-y border-rule py-1">
          {#each CELLS as kind (kind)}
            {#if strip[kind] > 0 || kind === "fits"}
              <li class="flex h-7 items-center justify-between gap-2">
                <span>{t.column[kind]}</span>
                <button
                  type="button"
                  disabled={strip[kind] === 0}
                  aria-label={t.table[kind](strip[kind])}
                  onclick={() => onfilter(column, kind)}
                  class={[
                    "rounded-md underline decoration-dotted underline-offset-4 hover:decoration-solid disabled:no-underline",
                    kind === "doesNotFit" && "text-problem",
                  ]}
                >
                  {preferences.count(strip[kind])}
                </button>
              </li>
            {/if}
          {/each}
        </ul>
      {/if}

      {#if shown !== null && shown.notices.length > 0}
        <ul class="flex flex-col gap-1.5 text-problem">
          {#each shown.notices as notice (notice.type)}<li>{said(t.notices, notice)}</li>{/each}
        </ul>
      {/if}

      <section class="flex flex-col gap-3">
        {#if detail.typeStep !== null && reading.type !== "text"}
          <Select
            label={t.column.misfits}
            value={misfits}
            options={MISFITS.map((value) => ({ value, label: t.column.misfitChoices[value] }))}
            onchange={(value: Misfits) => void setPart("misfits", reading, value)}
          />
        {/if}
      </section>

      <section>
        <SendField label={t.column.words} note={t.column.wordsNote} data value="" onsend={addWord} />
        <ul class="mt-1">
          {#each words as word (word)}
            <li class="flex h-8 items-center justify-between gap-2">
              <span class="min-w-0 truncate font-mono text-[0.8125rem]" title={word}>{word}</span>
              <IconButton
                label={t.column.dropWord(word)}
                icon={X}
                onclick={(event: MouseEvent) => dropWord(word, event)}
              />
            </li>
          {/each}
        </ul>
      </section>

      {#if shown !== null && shown.common.length > 0}
        <section>
          <h3 class="text-text-2">{t.column.common}</h3>
          <ul class="mt-1">
            {#each shown.common as value (value.text)}
              <li class="flex h-6 items-center justify-between gap-3">
                <span class="min-w-0 truncate font-mono text-[0.8125rem]" title={value.text}>
                  {value.text}
                </span>
                <span class="text-text-2">{preferences.count(value.rows)}</span>
              </li>
            {/each}
          </ul>
          <p class="mt-1 text-[0.78125rem] leading-4 text-text-3">
            {t.column.counted(shown.values, shown.different)}. {t.column.longest(shown.longest)}.
          </p>
        </section>
      {/if}

      {#key view.id}
        <Meaning table={table.id} column={view.id} value={view.meaning} />
      {/key}
    </div>
  {/if}
</Panel>
