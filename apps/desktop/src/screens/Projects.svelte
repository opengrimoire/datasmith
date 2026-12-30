<!--
  @component
  The first screen: a place for files, and the projects that exist.
-->
<script lang="ts">
  import Ellipsis from "@lucide/svelte/icons/ellipsis";
  import SettingsIcon from "@lucide/svelte/icons/settings-2";
  import { call, problemOf } from "../lib/api/client.ts";
  import type { Problem, ProjectCard } from "../lib/api/generated/commands.ts";
  import { system } from "../lib/api/system.ts";
  import ServerForm from "../lib/project/ServerForm.svelte";
  import { startExample, startWith, startWithServer } from "../lib/project/start.ts";
  import { workbench } from "../lib/project/workbench.svelte.ts";
  import Settings from "../lib/settings/Settings.svelte";
  import { preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";
  import DropField from "../lib/ui/DropField.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import Menu from "../lib/ui/Menu.svelte";
  import TitleBar from "../lib/app/TitleBar.svelte";
  import Trouble from "../lib/ui/Trouble.svelte";
  import { Attempt } from "../lib/ui/attempt.svelte.ts";

  const t = $derived(preferences.t);
  const attempt = new Attempt();

  let cards = $state.raw<ProjectCard[] | null>(null);
  let listProblem = $state.raw<Problem | null>(null);
  let settings = $state(false);
  let isConnecting = $state(false);
  let menu = $state.raw<{ card: ProjectCard; anchor: Element } | null>(null);

  const present = $derived(cards?.filter((card) => !card.deleted) ?? []);
  const deleted = $derived(cards?.filter((card) => card.deleted) ?? []);

  async function list(): Promise<void> {
    listProblem = null;
    try {
      cards = await call("projects", {});
    } catch (error) {
      listProblem = problemOf(error);
    }
  }
  void list();

  function open(card: ProjectCard): void {
    void attempt.run(() => workbench.ask("open_project", { key: card.key }));
  }

  /** Runs something that changes the list. */
  function change(work: () => Promise<unknown>): void {
    void attempt.run(work).then(list);
  }

  async function openRecipe(): Promise<void> {
    const path = await (await system).chooseRecipe();
    if (path !== null) await workbench.ask("open_recipe_file", { path });
  }

  /** The place of a project's button, for the menu that it opens. */
  function openMenu(card: ProjectCard, event: MouseEvent): void {
    if (event.currentTarget instanceof Element) menu = { card, anchor: event.currentTarget };
  }
</script>

<div class="flex h-full min-h-0 flex-col bg-frame">
  <TitleBar>
    {#if present.length > 0}
      <div class="flex items-center pl-3.5 font-semibold text-text-2">{t.common.app}</div>
    {/if}
    <div class="ml-auto flex items-center">
      <IconButton label={t.settings.title} icon={SettingsIcon} onclick={() => (settings = true)} />
    </div>
  </TitleBar>
  <div class="mx-1.5 mb-1.5 min-h-0 flex-1 overflow-y-auto rounded-lg border border-rule bg-surface">
    <main class="mx-auto flex max-w-3xl flex-col gap-6 px-6 py-8">
      <h1 class="text-xl leading-[1.625rem] font-semibold">
        {present.length > 0 ? t.projects.title : t.common.app}
      </h1>

      <div class="flex flex-col gap-2">
        <DropField
          small={present.length > 0}
          onfiles={(paths: string[]) => startWith(paths, t.projects.unnamed)}
        />
        <div class="-mx-3 flex flex-wrap">
          <Button
            kind="quiet"
            disabled={attempt.busy}
            onclick={() =>
              void attempt.run(() => startExample(t.projects.exampleName, preferences.shownLanguage))}
          >
            {t.projects.example}
          </Button>
          <Button
            kind="quiet"
            disabled={attempt.busy}
            aria-expanded={isConnecting}
            onclick={() => (isConnecting = !isConnecting)}
          >
            {t.files.useServer}
          </Button>
          <Button kind="quiet" disabled={attempt.busy} onclick={() => void attempt.run(openRecipe)}>
            {t.projects.openRecipe}
          </Button>
        </div>
        {#if isConnecting}
          <ServerForm server={null} onconnect={startWithServer} oncancel={() => (isConnecting = false)} />
        {/if}
        {#if attempt.problem !== null}
          <Trouble problem={attempt.problem} onclose={() => (attempt.problem = null)} />
        {/if}
        {#if workbench.attempt.problem !== null}
          <Trouble problem={workbench.attempt.problem} onclose={() => (workbench.attempt.problem = null)} />
        {/if}
        {#if listProblem !== null}<Trouble problem={listProblem} onretry={() => void list()} />{/if}
      </div>

      {#if present.length > 0}
        <table class="w-full border-collapse">
          <thead>
            <tr class="border-b border-rule-strong text-left text-text-2">
              <th class="h-8 font-semibold">{t.projects.name}</th>
              <th class="h-8 w-56 font-semibold">{t.projects.opened}</th>
              <th class="w-10"><span class="sr-only">{t.common.more}</span></th>
            </tr>
          </thead>
          <tbody>
            {#each present as card (card.key)}
              <tr class="border-b border-rule hover:bg-hover">
                <td class="max-w-0">
                  <button
                    type="button"
                    disabled={attempt.busy}
                    onclick={() => open(card)}
                    class="block h-10 w-full truncate rounded-md text-left font-semibold"
                  >
                    {card.name}
                  </button>
                </td>
                <td class="text-text-2">{preferences.moment(card.opened)}</td>
                <td>
                  <IconButton
                    label={t.projects.actions(card.name)}
                    icon={Ellipsis}
                    aria-haspopup="menu"
                    onclick={(event: MouseEvent) => openMenu(card, event)}
                  />
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}

      {#if deleted.length > 0}
        <section>
          <h2 class="text-text-2">{t.projects.deleted}</h2>
          <ul>
            {#each deleted as card (card.key)}
              <li class="flex items-center gap-2">
                <span class="min-w-0 truncate text-text-3">{card.name}</span>
                <Button kind="quiet" onclick={() => change(() => call("restore_project", { key: card.key }))}>
                  {t.projects.restore}
                </Button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    </main>
  </div>
</div>

{#if menu !== null}
  {const { card, anchor } = $derived(menu)}
  <Menu
    label={t.projects.actions(card.name)}
    {anchor}
    onclose={() => (menu = null)}
    actions={[
      { label: t.projects.open, act: () => open(card) },
      {
        label: t.projects.copy,
        act: () =>
          void attempt.run(() =>
            workbench.ask("copy_project", { key: card.key, name: t.projects.copyName(card.name) }),
          ),
      },
      {
        label: t.projects.delete,
        apart: true,
        act: () => change(() => call("delete_project", { key: card.key })),
      },
    ]}
  />
{/if}

{#if settings}<Settings onclose={() => (settings = false)} />{/if}
