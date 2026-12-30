<!--
  @component
  What somebody could still find out from the copy, in sentences with numbers, and a way to lower them.
-->
<script lang="ts">
  import type {
    BetterWay,
    ColumnName,
    CopyView,
    ProtectionView,
    RemainsView,
  } from "../../lib/api/generated/commands.ts";
  import type { Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import { columnOf, textOf, usefulOf } from "./words.ts";

  interface Props {
    view: ProtectionView;
    copy: CopyView;
    remains: RemainsView;
    protection: Protection;
    /** Shows the columns that a sentence is about. */
    onsee: (columns: readonly string[]) => void;
  }

  const { view, copy, remains, protection, onsee }: Props = $props();

  /** The columns whose usefulness is there without asking for it. */
  const FIRST = 8;
  let isWhole = $state(false);
  const useful = $derived(usefulOf(remains));
  const isCut = $derived(!isWhole && Math.max(useful.still.length, useful.related.length) > FIRST);

  const t = $derived(preferences.t);
  const about = $derived(new Intl.NumberFormat(preferences.region, { maximumSignificantDigits: 4 }));
  const strength = $derived(new Intl.NumberFormat(preferences.region, { maximumFractionDigits: 2 }));

  function names(columns: readonly ColumnName[]): string {
    return t.common.list(columns.map(({ name }) => name));
  }

  /** The sentences that are true for this copy. Each one has the columns that it is about. */
  const sentences = $derived.by(() => {
    const { people, descriptions, alone, few, secrets, sameSecret, events, tried, found, matched } = remains;
    const all: { text: string; columns: readonly ColumnName[]; isWarning: boolean }[] = [];
    // A copy that still waits for answers has nothing to measure. "Nobody is found" would read as a result.
    if (remains.blocks.length > 0 && descriptions.length + secrets.length + events.length === 0) {
      return [{ text: t.protect.nothingYet, columns: [], isWarning: false }];
    }
    if (descriptions.length === 0) {
      all.push({ text: t.protect.noDescriptions, columns: [], isWarning: false });
    } else {
      const text = `${t.protect.alone(alone, people, names(descriptions))} ${t.protect.few(few, copy.group)}`;
      all.push({ text, columns: descriptions, isWarning: few > 0 });
    }
    if (secrets.length > 0) {
      const text = t.protect.secret(sameSecret, names(secrets));
      all.push({ text, columns: secrets, isWarning: sameSecret > 0 });
    }
    if (events.length > 0 && tried > 0) {
      const text = t.protect.found(found, tried, names(events));
      all.push({ text, columns: events, isWarning: found.some((count) => count > 0) });
    }
    all.push({ text: t.protect.matched(matched, people), columns: [], isWarning: matched > 0 });
    return all;
  });
  const canImprove = $derived(remains.few > 0 && remains.descriptions.length > 0);
  const better = $derived(remains.better);
</script>

{#snippet way(found: BetterWay, isNearly: boolean)}
  <ul class="mt-1 flex flex-col gap-1">
    {#each found.changes as change (change.column.column)}
      <li>{t.protect.change(change.column.name, change.before, change.after)}</li>
    {/each}
  </ul>
  <p class="mt-1 text-text-2">
    {t.protect.lost(found.lost)}
    {#if found.heavy}{t.protect.heavy}{/if}
  </p>
  <div class="mt-2">
    <Button disabled={view.waits} onclick={() => void protection.accept(isNearly)}>{t.protect.use}</Button>
  </div>
{/snippet}

{#if remains.blocks.length > 0}
  <ul class="flex flex-col gap-2 text-problem">
    {#each remains.blocks as block, index (index)}
      {const column = $derived(columnOf(block))}
      <li>
        {textOf(t.protect.blocks, block)}
        {#if column !== null}
          <Button kind="quiet" onclick={() => onsee([column.column])}>{t.protect.see}</Button>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<section aria-busy={view.waits}>
  <h2 class="text-[0.9375rem] leading-[1.375rem] font-semibold">{t.protect.remains}</h2>
  {#if view.waits}
    <p class="text-text-2" role="status">{view.searches ? t.protect.searching : t.protect.measuring}</p>
  {/if}
  <div class={view.waits ? "text-text-3" : ""}>
    {#if remains.worse}<p class="mt-1 text-problem">{t.protect.worse}</p>{/if}
    <ul class="border-t border-rule">
      {#each sentences as { text, columns, isWarning }, index (index)}
        <li class="border-b border-rule py-2.5">
          <p class={isWarning ? "" : "text-text-2"}>{text}</p>
          {#if columns.length > 0}
            <div class="-ml-3 flex gap-1">
              <Button kind="quiet" onclick={() => onsee(columns.map(({ column }) => column))}>
                {t.protect.see}
              </Button>
              {#if index === 0 && canImprove && better === null}
                <Button kind="quiet" disabled={view.waits} onclick={() => void protection.search()}>
                  {t.protect.improve}
                </Button>
              {/if}
            </div>
          {/if}
        </li>
        {#if index === 0 && view.unfound !== null}
          <li><Trouble problem={view.unfound} onretry={() => void protection.search()} /></li>
        {:else if index === 0 && better !== null}
          <li class="border-b border-rule py-2.5">
            {#if better.type === "tooMany"}
              <p>{t.protect.tooMany}</p>
            {:else if better.small === 0}
              <p>{t.protect.already}</p>
            {:else if better.whole === null && better.nearly === null}
              <p>{t.protect.noBetter(copy.group)}</p>
            {:else}
              {#if better.whole !== null}
                <p class="font-semibold">{t.protect.better(copy.group)}</p>
                {@render way(better.whole, false)}
              {/if}
              {#if better.nearly !== null}
                <p class="mt-3 font-semibold">{t.protect.nearly(better.nearly.small)}</p>
                {@render way(better.nearly, true)}
              {/if}
              {#if !better.complete}<p class="mt-2 text-text-2">{t.protect.incomplete}</p>{/if}
            {/if}
          </li>
        {/if}
      {/each}
      {#if remains.leftOut > 0}
        <li class="border-b border-rule py-2.5">{t.protect.leftOut(remains.leftOut, remains.leftRows)}</li>
      {/if}
    </ul>
    <p class="pt-2.5 text-text-2">{t.protect.limits}</p>
    {#if !copy.accepted && remains.blocks.length === 0}<p class="pt-2.5">{t.protect.accepts}</p>{/if}
  </div>
</section>

{#if useful.still.length > 0 || useful.related.length > 0}
  <section class={view.waits ? "text-text-3" : ""}>
    <h2 class="pb-1 text-[0.9375rem] leading-[1.375rem] font-semibold">{t.protect.useful}</h2>
    <ul class="flex flex-col gap-1 text-text-2">
      {#each isWhole ? useful.still : useful.still.slice(0, FIRST) as { column, different, average } (`${column.table} ${column.column}`)}
        <li>
          {average === null
            ? t.protect.different(column.name, ...different)
            : t.protect.average(column.name, about.format(average[0]), about.format(average[1]))}
        </li>
      {/each}
      {#each isWhole ? useful.related : useful.related.slice(0, FIRST) as { one, other, together } (`${one.column} ${other.column}`)}
        <li>
          {t.protect.related(
            one.name,
            other.name,
            strength.format(together[0]),
            strength.format(together[1]),
          )}
        </li>
      {/each}
    </ul>
    {#if isCut}<Button kind="quiet" onclick={() => (isWhole = true)}>{t.protect.showAll}</Button>{/if}
  </section>
{/if}
