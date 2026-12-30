<!--
  @component
  One table: who its rows are about, and one row for each column.
-->
<script lang="ts">
  import type { PeopleTable } from "../../lib/api/generated/commands.ts";
  import type { Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Column from "./Column.svelte";
  import { whoOf, whoValue } from "./words.ts";

  interface Props {
    table: PeopleTable;
    protection: Protection;
    /** The columns that a sentence about the copy names. */
    marked: ReadonlySet<string>;
  }

  const { table, protection, marked }: Props = $props();

  const t = $derived(preferences.t);
  const names = $derived(new Map(table.columns.map(({ id, name }) => [id, name])));
  const people = $derived([
    ...(table.who === null && table.guess === null ? [{ value: "", label: t.protect.whoOpen }] : []),
    ...table.columns.map(({ id, name }) => ({ value: `column ${id}`, label: t.protect.whoColumn(name) })),
    ...table.ways.map((way) => ({
      value: `through ${way.relation}`,
      label: t.protect.whoThrough(way.table),
    })),
    { value: "nobody", label: t.protect.whoNobody },
  ]);
  /** The guesses about calculated columns that nobody confirmed. */
  const guessed = $derived(
    table.guessedLinks.filter(({ link }) => !table.links.some((known) => known.result === link.result)),
  );

  function linkText(link: PeopleTable["links"][number]): string {
    const nameOf = (id: string): string => names.get(id) ?? "";
    return t.protect.link(nameOf(link.result), link.parts.map(nameOf), link.product);
  }

  function decide(value: string): void {
    const who = whoOf(value);
    if (who !== null) void protection.agree({ people: [{ table: table.id, who }], columns: [], links: [] });
  }
</script>

<section id="people-{table.id}" class="@container/people">
  <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold break-words">{table.name}</h2>
  <div class="flex flex-wrap items-center gap-x-2 pb-2">
    <span class="text-text-2">{t.protect.about}</span>
    <Select
      label="{table.name}: {t.protect.about}"
      showLabel={false}
      inline
      value={whoValue(table.who ?? table.guess)}
      options={people}
      onchange={decide}
    />
    {#if table.who === null && table.guess !== null}
      <Button kind="quiet" onclick={() => decide(whoValue(table.guess))}>{t.protect.confirmOne}</Button>
    {/if}
  </div>
  {#if table.who === null && table.guess === null}
    <p class="max-w-prose pb-2 text-text-2">{t.protect.whoAsk}</p>
  {/if}
  {#if table.links.length > 0 || guessed.length > 0}
    <div class="pb-2 text-text-2">
      {t.protect.calculated}
      <ul>
        {#each table.links as link (link.result)}<li>{linkText(link)}</li>{/each}
        {#each guessed as { link, right, of } (link.result)}
          <li class="flex flex-wrap items-center gap-x-2">
            {linkText(link)}, {t.protect.linkRows(right, of)}
            <Button
              kind="quiet"
              onclick={() =>
                void protection.agree({
                  people: [],
                  columns: [],
                  links: [{ table: table.id, links: [...table.links, link] }],
                })}
            >
              {t.protect.confirmOne}
            </Button>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
  <div
    aria-hidden="true"
    class="hidden grid-cols-[3fr_3fr_3fr_4fr] gap-x-4 border-b border-rule-strong pb-1 text-[0.78125rem] leading-4 text-text-2 @min-[40rem]/people:grid"
  >
    <span>{t.protect.column}</span><span>{t.protect.is}</span><span>{t.protect.happens}</span>
    <span>{t.protect.before} → {t.protect.after}</span>
  </div>
  <ul class="border-t border-rule @min-[40rem]/people:border-t-0">
    {#each table.columns as column (column.id)}
      <Column {column} table={table.id} {protection} isMarked={marked.has(column.id)} />
    {/each}
  </ul>
</section>
