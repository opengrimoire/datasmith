<!--
  @component
  All shared pieces on one page, to look at them together. Only the development build has it.
-->
<script lang="ts">
  import Trash from "@lucide/svelte/icons/trash-2";
  import Undo from "@lucide/svelte/icons/undo-2";
  import { type Choice, type Language, type Theme, preferences } from "../lib/settings/preferences.svelte.ts";
  import Button from "../lib/ui/Button.svelte";
  import Dialog from "../lib/ui/Dialog.svelte";
  import Field from "../lib/ui/Field.svelte";
  import IconButton from "../lib/ui/IconButton.svelte";
  import Menu from "../lib/ui/Menu.svelte";
  import Panel from "../lib/ui/Panel.svelte";
  import Select from "../lib/ui/Select.svelte";

  const t = $derived(preferences.t);
  const colors = ["text", "text-2", "text-3", "accent", "guard", "problem", "danger"];
  const backgrounds = ["frame", "surface", "raised", "hover", "touched", "guard-bg"];
  const separators = [
    { value: ";", label: "semicolon" },
    { value: ",", label: "comma" },
    { value: "|", label: "vertical bar", note: "No line has it", disabled: true },
  ];

  let name = $state("ventas");
  let separator = $state(";");
  let dialog = $state(false);
  let panel = $state(true);
  let opener = $state<HTMLButtonElement>();
  let menu = $state(false);
</script>

<div class="@container/work relative flex h-full bg-surface">
  <main class="min-w-0 flex-1 space-y-8 overflow-y-auto p-6">
    <h1 class="text-xl leading-[1.625rem] font-semibold">Pieces</h1>
    <section class="flex max-w-xl gap-4">
      <div class="flex-1">
        <Select
          label={t.settings.theme}
          value={preferences.theme}
          options={[
            { value: "system", label: t.settings.system },
            { value: "light", label: t.settings.light },
            { value: "dark", label: t.settings.dark },
          ]}
          onchange={(value: Choice<Theme>) => (preferences.theme = value)}
        />
      </div>
      <div class="flex-1">
        <Select
          label={t.settings.language}
          value={preferences.language}
          options={[
            { value: "system", label: t.settings.system },
            { value: "en", label: "English" },
            { value: "es", label: "Español" },
          ]}
          onchange={(value: Choice<Language>) => (preferences.language = value)}
        />
      </div>
    </section>
    <section class="flex flex-wrap items-center gap-2">
      <Button kind="main">Save database</Button>
      <Button bind:element={opener} aria-haspopup="menu" onclick={() => (menu = !menu)}>Open menu</Button>
      <Button kind="quiet" onclick={() => (panel = !panel)}>Panel</Button>
      <Button kind="danger" onclick={() => (dialog = true)}>Delete key</Button>
      <Button disabled>Not now</Button>
      <IconButton label="Undo" keys="Ctrl+Z" icon={Undo} />
      <IconButton label="Delete" icon={Trash} disabled />
    </section>
    <section class="grid max-w-xl grid-cols-2 gap-4">
      <Field label="Name" bind:value={name} note="Letters and numbers" />
      <Field label="Value" bind:value={name} data problem="Two columns have this name." />
    </section>
    <p class="max-w-[68ch]">
      Starts in <b>row 4</b>, separated by
      <Select
        label="Separator"
        inline
        value={separator}
        options={separators}
        onchange={(value: string) => (separator = value)}
      />, text in
      <b>Windows-1252</b>.
    </p>
    <section>
      {#each backgrounds as background (background)}
        <div class="flex gap-6 px-3 py-1.5" style:background="var(--{background})">
          <span class="w-20">{background}</span>
          {#each colors as color (color)}<span style:color="var(--{color})">{color} 0O 1l</span>{/each}
        </div>
      {/each}
    </section>
  </main>
  {#if panel}
    <Panel title="Fecha de la venta" onclose={() => (panel = false)}>
      <p class="text-text-2">Day, month, year, because 14 values allow only this.</p>
    </Panel>
  {/if}
</div>

{#if menu && opener !== undefined}
  <Menu
    label="Example"
    anchor={opener}
    onclose={() => (menu = false)}
    actions={[
      { label: "Rename", keys: "F2", act: () => undefined },
      { label: "Copy", act: () => undefined },
      { label: "Cannot be used", disabled: true, act: () => undefined },
      { label: "Delete", danger: true, apart: true, act: () => (dialog = true) },
    ]}
  />
{/if}

{#if dialog}
  <Dialog title="Delete this key?" onclose={() => (dialog = false)}>
    Copies that you already made will still open. New copies will have other codes for the same people.
    {#snippet actions()}
      <Button onclick={() => (dialog = false)}>{t.common.cancel}</Button>
      <Button kind="danger" onclick={() => (dialog = false)}>Delete key</Button>
    {/snippet}
  </Dialog>
{/if}
