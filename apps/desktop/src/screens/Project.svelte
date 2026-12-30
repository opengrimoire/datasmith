<!--
  @component
  An open project: its files or steps at the left, and the visible part at the right.
-->
<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Redo from "@lucide/svelte/icons/redo-2";
  import SettingsIcon from "@lucide/svelte/icons/settings-2";
  import Undo from "@lucide/svelte/icons/undo-2";
  import type { ProjectView } from "../lib/api/generated/commands.ts";
  import { system } from "../lib/api/system.ts";
  import { Place, type Tab } from "../lib/project/place.svelte.ts";
  import { Protection } from "../lib/project/protection.svelte.ts";
  import { workbench } from "../lib/project/workbench.svelte.ts";
  import Settings from "../lib/settings/Settings.svelte";
  import { preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";
  import Dialog from "../lib/ui/Dialog.svelte";
  import EditableName from "../lib/ui/EditableName.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import TitleBar from "../lib/app/TitleBar.svelte";
  import Trouble from "../lib/ui/Trouble.svelte";
  import Clean from "./clean/Clean.svelte";
  import Database from "./database/Database.svelte";
  import Steps from "./clean/Steps.svelte";
  import FileList from "./files/FileList.svelte";
  import Files from "./files/Files.svelte";
  import Copies from "./protect/Copies.svelte";
  import Protect from "./protect/Protect.svelte";
  import Run from "./run/Run.svelte";
  import Sums from "./run/Sums.svelte";
  import Progress from "./Progress.svelte";
  import Work from "./Work.svelte";

  const { project }: { project: ProjectView } = $props();

  const place = new Place(() => project);
  const t = $derived(preferences.t);
  const tabs = $derived<Tab[]>(
    project.tables.length > 0 ? ["files", "clean", "database", "protect", "run"] : ["files"],
  );
  const protection = new Protection(
    () => project,
    () => place.tab === "protect",
  );

  const isSaving = $derived(workbench.work?.saving === true);

  let settings = $state(false);
  /** What waits for an answer, because it would stop a run. */
  let leaving = $state<"project" | "window" | null>(null);
  let tabList = $state<HTMLDivElement>();

  $effect(() => {
    const stop = system.then((system) => system.onLeave(() => (leaving = "window")));
    return () => void stop.then((stop) => stop());
  });

  // A run that ended needs no question.
  $effect(() => {
    if (!isSaving) leaving = null;
  });

  function close(): void {
    if (isSaving) leaving = "project";
    else void workbench.close();
  }

  function leave(): void {
    if (leaving === "window") void workbench.beside(async () => (await system).leave());
    else void workbench.close();
    leaving = null;
  }

  /** Questions that a tab has. */
  function questions(tab: Tab): number {
    const { drafts, proposals } = project;
    const waiting = { files: drafts.length, clean: project.questions, database: proposals.length };
    return { ...waiting, protect: 0, run: 0 }[tab];
  }

  /** True when the person writes in a field, where the keys belong to the text. */
  function writes(event: KeyboardEvent): boolean {
    const target = event.target;
    return target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
  }

  /** True when something stands beside the table or the database. */
  function isOpen(): boolean {
    if (place.tab === "database") return place.isDetailed;
    if (place.tab === "protect") return false;
    return place.form !== null || place.unites || place.column !== null;
  }

  /** True when the keys that save go to the tab with the save. A protected copy has its own save. */
  function savesElsewhere(): boolean {
    return place.tab !== "run" && place.tab !== "protect" && tabs.includes("run");
  }

  function closeBeside(): void {
    if (place.tab === "database") place.isDetailed = false;
    else place.column = null;
  }

  function showDetails(table: string): void {
    place.choose(table);
    place.isDetailed = true;
  }

  function pressed(event: KeyboardEvent): void {
    if (event.defaultPrevented || settings || leaving !== null) return;
    const control = event.ctrlKey || event.metaKey;
    const key = event.key.toLowerCase();
    const tab = tabs[Number(event.key) - 1];
    if (control && key === "z" && !writes(event)) {
      const command = event.shiftKey ? "redo" : "undo";
      if (event.shiftKey ? project.canRedo : project.canUndo) void workbench.act(command, {});
    } else if (control && tab !== undefined) {
      place.tab = tab;
    } else if (control && event.key === "Enter" && savesElsewhere()) {
      place.tab = "run";
    } else if (event.key === "Escape" && !writes(event) && isOpen()) {
      closeBeside();
    } else {
      return;
    }
    event.preventDefault();
  }

  /** The arrows move between the tabs, as in every list of tabs. */
  function moveTab(event: KeyboardEvent): void {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    const next = tabs[tabs.indexOf(place.tab) + step];
    if (step === 0 || next === undefined) return;
    event.preventDefault();
    place.tab = next;
    tabList?.querySelector<HTMLElement>(`[data-tab=${next}]`)?.focus();
  }
</script>

<svelte:window onkeydown={pressed} />

<div class="flex h-full min-h-0 flex-col bg-frame">
  <TitleBar>
    <div class="flex w-60 max-w-[35vw] shrink-0 items-center gap-1 pr-2 pl-1.5">
      <IconButton label={t.projects.title} icon={ArrowLeft} onclick={close} />
      <div class="min-w-0 flex-1">
        <EditableName
          label={t.project.rename}
          value={project.name}
          look="font-semibold"
          onchange={(name: string) => workbench.change({ type: "renameProject", name })}
        />
      </div>
    </div>
    <div bind:this={tabList} role="tablist" class="flex min-w-0 items-center gap-x-5 overflow-hidden pl-1">
      {#each tabs as tab (tab)}
        {const waiting = $derived(questions(tab))}
        <button
          type="button"
          role="tab"
          data-tab={tab}
          aria-selected={place.tab === tab}
          tabindex={place.tab === tab ? 0 : -1}
          onclick={() => (place.tab = tab)}
          onkeydown={moveTab}
          class={[
            "h-7 border-y-2 border-t-transparent px-0.5 font-semibold whitespace-nowrap",
            place.tab === tab ? "border-b-accent" : "border-b-transparent text-text-2 hover:text-text",
          ]}
        >
          {t.project[tab]}
          {#if waiting > 0}<span class="text-problem" title={t.project.questions(waiting)}>
              {preferences.count(waiting)}
            </span>{/if}
        </button>
      {/each}
    </div>
    <div class="ml-auto flex shrink-0 items-center pl-3">
      <Progress />
      <IconButton
        label={t.common.undo}
        keys="Ctrl+Z"
        icon={Undo}
        disabled={!project.canUndo}
        onclick={() => void workbench.act("undo", {})}
      />
      <IconButton
        label={t.common.redo}
        keys="Ctrl+Shift+Z"
        icon={Redo}
        disabled={!project.canRedo}
        onclick={() => void workbench.act("redo", {})}
      />
      <IconButton label={t.settings.title} icon={SettingsIcon} onclick={() => (settings = true)} />
    </div>
  </TitleBar>
  <div class="flex min-h-0 flex-1">
    <nav class="on-frame flex w-60 max-w-[35vw] shrink-0 flex-col bg-frame pt-1.5" aria-label={project.name}>
      <div class="min-h-0 flex-1 overflow-y-auto">
        {#if place.tab === "files"}
          <FileList {project} {place} />
        {:else if place.tab === "protect"}
          <Copies {protection} />
        {:else if place.tab === "run"}
          <Sums {project} onchoose={(table: string) => place.open(table)} />
        {:else if place.tab === "database"}
          <Sums {project} chosen={place.table?.id ?? null} onchoose={showDetails} />
        {:else if place.table !== null}
          <Steps table={place.table} tables={project.tables} {place} />
        {/if}
      </div>
    </nav>

    <main
      class="mr-1.5 mb-1.5 flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg border border-rule bg-surface"
    >
      <Work {project} />
      {#if workbench.attempt.problem !== null}
        <div class="border-b border-rule px-4">
          <Trouble problem={workbench.attempt.problem} onclose={() => (workbench.attempt.problem = null)} />
        </div>
      {/if}
      {#if workbench.aside !== null}
        <div class="border-b border-rule px-4">
          <Trouble problem={workbench.aside} onclose={() => (workbench.aside = null)} />
        </div>
      {/if}
      <div class="min-h-0 flex-1">
        {#if place.tab === "files"}
          <Files {project} {place} />
        {:else if place.tab === "protect"}
          <Protect {project} {protection} />
        {:else if place.tab === "run"}
          <Run {project} {place} />
        {:else if place.tab === "database"}
          <Database {project} {place} />
        {:else if place.table !== null}
          <Clean {project} table={place.table} {place} />
        {/if}
      </div>
    </main>
  </div>
</div>

{#if settings}<Settings onclose={() => (settings = false)} />{/if}
{#if leaving !== null}
  <Dialog title={t.project.leaving} onclose={() => (leaving = null)}>
    <p>{t.project.leavingStops}</p>
    {#snippet actions()}
      <Button onclick={() => (leaving = null)}>{t.project.stay}</Button>
      <Button kind="danger" onclick={leave}>{t.project.leave}</Button>
    {/snippet}
  </Dialog>
{/if}
