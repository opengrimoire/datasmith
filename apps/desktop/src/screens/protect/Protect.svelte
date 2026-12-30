<!--
  @component
  The protected copies of the project: what each column says about people, what happens to it in the copy, and what
  somebody could still find out.
-->
<script lang="ts">
  import type { ProjectView, ReceiverName } from "../../lib/api/generated/commands.ts";
  import { isLookedAt, proposed, undecided, type Protection } from "../../lib/project/protection.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Dialog from "../../lib/ui/Dialog.svelte";
  import EditableName from "../../lib/ui/EditableName.svelte";
  import Select from "../../lib/ui/Select.svelte";
  import Trouble from "../../lib/ui/Trouble.svelte";
  import CopySettings from "./CopySettings.svelte";
  import { placeName } from "../run/words.ts";
  import Ended from "./Ended.svelte";
  import LastCopies from "./LastCopies.svelte";
  import NewCopy from "./NewCopy.svelte";
  import People from "./People.svelte";
  import Remains from "./Remains.svelte";
  import { whyNot } from "./words.ts";

  interface Props {
    project: ProjectView;
    protection: Protection;
  }

  const { project, protection }: Props = $props();

  const RECEIVERS: readonly ReceiverName[] = ["team", "organization", "everybody"];
  const t = $derived(preferences.t);
  const view = $derived(protection.view);
  const copy = $derived(view?.copy ?? null);
  const receivers = $derived(RECEIVERS.map((value) => ({ value, ...t.protect.receivers[value] })));
  const waiting = $derived(view?.tables.reduce((sum, table) => sum + undecided(table).length, 0) ?? 0);
  /** The tables where the app cannot tell who the rows are about. Until they have an answer, their columns are unclear. */
  const unclear = $derived(
    view?.tables.filter((table) => isLookedAt(table) && table.who === null && table.guess === null) ?? [],
  );
  const reason = $derived(view === null || copy === null ? null : whyNot(view, copy, project));
  /** What the button says: to save, or what stops it. */
  const saveText = $derived.by(() => {
    if (view?.saves === true) return t.protect.saving;
    if (reason === null || reason.type === "waits") return t.protect.save;
    if (reason.type === "leftovers") return t.protect.why.leftovers(reason.count);
    if (reason.type === "blocks") return t.protect.why.blocks(reason.count);
    return t.protect.why[reason.type];
  });

  let isDropping = $state(false);
  let tables = $state<HTMLDivElement>();
  /** The columns that a sentence is about. */
  let marked = $state.raw<ReadonlySet<string>>(new Set());

  function see(columns: readonly string[]): void {
    marked = new Set(columns);
    const [first] = columns;
    if (first === undefined) return;
    tables?.querySelector(`[data-column="${CSS.escape(first)}"]`)?.scrollIntoView({ block: "center" });
  }

  function pressed(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
    if (copy === null || reason !== null || isDropping) return;
    event.preventDefault();
    void protection.save();
  }
</script>

<svelte:window onkeydown={pressed} />

{#if protection.problem !== null}
  <div class="px-6 pt-5"><Trouble problem={protection.problem} onretry={() => void protection.ask()} /></div>
{/if}
{#if view !== null && protection.isNew}
  <NewCopy {protection} isFirst={view.copies.length === 0} />
{:else if view !== null && copy !== null}
  <div class="flex h-full min-h-0 flex-col">
    <header class="flex flex-wrap items-center gap-x-6 gap-y-2 bg-guard-bg px-6 py-2.5">
      <div class="min-w-0 flex-1">
        <EditableName
          label={t.protect.rename}
          value={copy.name}
          look="text-xl leading-[1.625rem] font-semibold"
          onchange={(name: string) => protection.change({ type: "rename", name })}
        />
        <Select
          label={t.protect.receives}
          showLabel={false}
          inline
          value={copy.receiver}
          options={receivers}
          onchange={(receiver: ReceiverName) => {
            if (receiver !== copy.receiver) void protection.change({ type: "receiver", receiver });
          }}
        />
      </div>
      <Button
        kind="main"
        title={reason === null ? "Ctrl+Enter" : undefined}
        disabled={reason !== null}
        onclick={() => void protection.save()}
      >
        {saveText}
      </Button>
    </header>
    <div class="@container/copy min-h-0 flex-1">
      <div
        class="flex h-full flex-col overflow-y-auto @min-[54rem]/copy:flex-row @min-[54rem]/copy:overflow-hidden"
      >
        <aside
          class="flex flex-col gap-6 border-rule px-6 py-5 @min-[54rem]/copy:order-2 @min-[54rem]/copy:w-[20rem] @min-[54rem]/copy:shrink-0 @min-[54rem]/copy:overflow-y-auto @min-[54rem]/copy:border-l"
        >
          {#if view.problem !== null}
            <Trouble problem={view.problem} onretry={() => void protection.again()} />
          {/if}
          {#if view.end !== null}<Ended
              end={view.end}
              place={copy.place === null
                ? null
                : copy.kind === "postgres"
                  ? placeName(copy.kind, copy.place)
                  : copy.place}
              onretry={() => void protection.save()}
            />{/if}
          {#if protection.remains !== null}
            <Remains {view} {copy} remains={protection.remains} {protection} onsee={see} />
          {/if}
          <CopySettings {copy} copies={view.copies} {protection} ondrop={() => (isDropping = true)} />
        </aside>
        <div
          bind:this={tables}
          class="flex min-w-0 flex-col gap-8 px-6 py-5 @min-[54rem]/copy:order-1 @min-[54rem]/copy:flex-1 @min-[54rem]/copy:overflow-y-auto {waiting >
          0
            ? 'order-first'
            : ''}"
        >
          {#if waiting > 0 && unclear.length > 0}
            <p class="max-w-prose">{t.protect.whoFirst(t.common.list(unclear.map(({ name }) => name)))}</p>
          {:else if waiting > 0}
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
              <p class="max-w-prose min-w-0 flex-1 basis-72">{t.protect.waiting(waiting)}</p>
              <Button disabled={view.waits} onclick={() => void protection.agree(proposed(view.tables))}>
                {t.protect.confirm(waiting)}
              </Button>
            </div>
          {/if}
          {#each view.tables.filter(isLookedAt) as table (table.id)}
            <People {table} {protection} {marked} />
          {:else}
            {#if view.waits}<p class="text-text-2" role="status">{t.protect.looking}</p>{/if}
          {/each}
          {#if view.runs.length > 0}<LastCopies runs={view.runs} />{/if}
        </div>
      </div>
    </div>
  </div>
{:else if view !== null && view.waits}
  <p class="px-6 pt-5 text-text-2" role="status">{t.protect.looking}</p>
{/if}

{#if isDropping && copy !== null}
  <Dialog title={t.protect.dropTitle(copy.name)} onclose={() => (isDropping = false)}>
    <p>{t.protect.dropNote}</p>
    {#snippet actions()}
      <Button onclick={() => (isDropping = false)}>{t.common.cancel}</Button>
      <Button
        kind="danger"
        onclick={() => {
          isDropping = false;
          void protection.drop();
        }}
      >
        {t.protect.drop}
      </Button>
    {/snippet}
  </Dialog>
{/if}
