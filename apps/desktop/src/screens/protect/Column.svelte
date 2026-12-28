<!--
  @component
  One column of a table: what it says about a person, what happens to it, and one value before and after.
-->
<script lang="ts">
  import type {
    AboutName,
    MethodName,
    PeopleColumn,
    PeriodName,
    WayName,
  } from "../../lib/api/generated/commands.ts";
  import type { Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { show } from "../../lib/table/format.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import SendField from "../../lib/ui/SendField.svelte";
  import {
    aboutOf,
    CLASSES,
    IDENTIFIERS,
    methodOf,
    PERIODS,
    textOf,
    valueOf,
    type AboutValue,
  } from "./words.ts";

  interface Props {
    /** The table of the column. */
    table: string;
    column: PeopleColumn;
    protection: Protection;
    isMarked: boolean;
  }

  const { table, column, protection, isMarked }: Props = $props();

  const t = $derived(preferences.t);
  const says = $derived<AboutName | null>(column.about ?? column.guess);
  const isOpen = $derived(column.about === null || column.method === null);
  const abouts = $derived<{ value: AboutValue; label: string }[]>([
    ...CLASSES.map((value) => ({ value, label: t.protect.classes[value] })),
    ...IDENTIFIERS.map((value) => ({ value, label: t.protect.identifiers[value] })),
    { value: "identifies", label: t.protect.classes.identifies },
  ]);
  const ways = $derived(
    column.ways.map((value) => ({ value, label: t.protect.ways[value], note: t.protect.wayNotes[value] })),
  );
  const periods = $derived(PERIODS.map((value) => ({ value, label: t.protect.periods[value] })));
  const reason = $derived(
    column.about === null && column.guess !== null ? textOf(t.protect.reasons, column.guess.reason) : null,
  );

  function example(text: string | null): string {
    return text === null ? "\u2013" : show(text, column.kind, preferences.marks, t.values);
  }

  function agree(about: AboutName): void {
    const { class: chosen, identifier } = about;
    void protection.agree({
      people: [],
      columns: [{ table, column: column.id, class: chosen, identifier }],
      links: [],
    });
  }

  function use(method: MethodName): Promise<boolean> {
    return protection.change({ type: "methods", columns: [{ table, column: column.id, method }] });
  }

  /** Reads a whole number that a person wrote, or `null` for something else. */
  function whole(text: string): number | null {
    return /^[1-9]\d{0,5}$/.test(text.trim()) ? Number(text) : null;
  }
</script>

{#snippet details(method: MethodName)}
  {#if method.type === "period"}
    <Select
      label="{column.name}: {t.protect.period}"
      showLabel={false}
      inline
      value={method.to}
      options={periods}
      onchange={(to: PeriodName) => void use({ type: "period", to })}
    />
  {:else if method.type === "range"}
    <div class="mt-1 grid max-w-48 gap-2">
      <SendField
        label={t.protect.size}
        value={method.size}
        inputmode="numeric"
        onsend={(size: string) => use({ ...method, size: size.trim() })}
      />
      <SendField
        label={t.protect.least}
        value={method.least ?? ""}
        inputmode="numeric"
        onsend={(least: string) => use({ ...method, least: least.trim() === "" ? null : least.trim() })}
      />
      <SendField
        label={t.protect.most}
        value={method.most ?? ""}
        inputmode="numeric"
        note={t.protect.noLimit}
        onsend={(most: string) => use({ ...method, most: most.trim() === "" ? null : most.trim() })}
      />
    </div>
  {:else if method.type === "start"}
    <div class="mt-1 max-w-48">
      <SendField
        label={t.protect.letters}
        value={String(method.letters)}
        inputmode="numeric"
        onsend={(text: string) => {
          const letters = whole(text);
          return letters === null ? Promise.resolve(false) : use({ type: "start", letters });
        }}
      />
    </div>
  {/if}
{/snippet}

<li
  data-column={column.id}
  class={[
    "grid grid-cols-2 gap-x-4 gap-y-1 border-b border-rule py-2 @min-[40rem]/people:grid-cols-[3fr_3fr_3fr_4fr]",
    isMarked && "bg-touched",
  ]}
>
  <span class="min-w-0 font-semibold break-words">{column.name}</span>
  <div class="min-w-0">
    <Select
      label="{column.name}: {t.protect.is}"
      showLabel={false}
      inline
      value={says === null ? "other" : valueOf(says)}
      options={abouts}
      onchange={(value: AboutValue) => agree(aboutOf(value))}
    />
    {#if reason !== null}<p class="text-[0.78125rem] leading-4 text-text-2">{reason}</p>{/if}
  </div>
  <div class="min-w-0">
    {#if column.about !== null && column.method !== null}
      <Select
        label="{column.name}: {t.protect.happens}"
        showLabel={false}
        inline
        value={column.method.type}
        options={ways}
        onchange={(way: WayName) => {
          if (way !== column.method?.type) void use(methodOf(way, column));
        }}
      />
      {@render details(column.method)}
    {:else if isOpen && says !== null}
      {#if column.guess !== null}<span class="text-text-2">
          {t.protect.ways[column.guess.method.type]}
        </span>{/if}
      <Button kind="quiet" onclick={() => agree(says)}>{t.protect.confirmOne}</Button>
    {/if}
  </div>
  <p class="min-w-0 font-mono text-[0.8125rem] leading-5 break-words">
    <span class="text-text-2">{example(column.before)}</span>
    {#if !isOpen}
      →
      {#if column.method?.type === "remove"}
        <span class="font-sans text-text-3">{t.protect.notThere}</span>
      {:else if column.after !== null || !(protection.view?.waits ?? true)}
        <span class="text-guard">{example(column.after)}</span>
      {/if}
    {/if}
  </p>
</li>
