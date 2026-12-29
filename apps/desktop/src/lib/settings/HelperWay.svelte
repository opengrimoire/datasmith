<!--
  @component
  How this computer reaches a language model. It is off until a person chooses a way.
-->
<script lang="ts">
  import type { HelperForm, HelperWay } from "../api/generated/commands.ts";
  import { helper } from "../project/helper.svelte.ts";
  import { type WayDraft, draftOf, isSameWay, receiver, wayOf, withChoice } from "../project/helper.ts";
  import { Attempt } from "../ui/attempt.svelte.ts";
  import Button from "../ui/Button.svelte";
  import Field from "../ui/Field.svelte";
  import Select from "../ui/Select.svelte";
  import Trouble from "../ui/Trouble.svelte";
  import { preferences } from "./preferences.svelte.ts";

  const t = $derived(preferences.t);
  const texts = $derived(t.settings.helper);
  const loading = new Attempt();
  const saving = new Attempt();
  let draft = $state.raw<WayDraft | null>(null);
  let key = $state("");

  function load(): void {
    void loading.run(async () => {
      await helper.load();
      if (helper.view !== null) draft = draftOf(helper.view);
    });
  }
  load();

  const sends = $derived(draft?.type === "service" || draft?.type === "local");
  const saved = $derived(helper.view?.way);
  const isChanged = $derived(
    draft !== null && saved !== undefined && (!isSameWay(wayOf(draft), saved) || key.trim() !== ""),
  );
  const contacts = $derived.by(() => {
    const way = helper.view?.way;
    const host = way === undefined ? null : receiver(way);
    if (host !== null) return texts.contacts.sends(host);
    return way?.type === "paste" ? texts.contacts.paste : texts.contacts.off;
  });

  function choose(type: HelperWay["type"], form: HelperForm): void {
    if (draft === null || helper.view === null) return;
    draft = withChoice(helper.view, draft, type, form);
    key = "";
    // A way that needs nothing more is chosen at once.
    if (type === "off" || type === "paste") save();
  }

  function save(): void {
    const wanted = draft;
    if (wanted === null) return;
    void saving.run(async () => {
      await helper.choose(wayOf(wanted));
      if (wanted.type === "service" && key.trim() !== "") await helper.keep(key);
      key = "";
      if (helper.view !== null) draft = draftOf(helper.view);
    });
  }

  function forget(): void {
    void saving.run(() => helper.keep(null));
  }
</script>

<section class="col-span-2 flex flex-col gap-3 border-t border-rule pt-4">
  <h3 class="font-semibold text-text">{texts.title}</h3>
  {#if loading.problem !== null}
    <Trouble problem={loading.problem} onretry={load} />
  {:else if draft !== null}
    {const now = $derived(draft)}
    <Select
      label={texts.way}
      value={now.type}
      options={[
        { value: "off", label: texts.ways.off },
        { value: "paste", label: texts.ways.paste },
        { value: "service", label: texts.ways.service },
        { value: "local", label: texts.ways.local },
      ]}
      disabled={saving.busy}
      onchange={(type: HelperWay["type"]) => choose(type, now.form)}
    />
    {#if now.type === "service"}
      <Select
        label={texts.form}
        value={now.form}
        options={[
          { value: "anthropic", label: texts.forms.anthropic },
          { value: "openAi", label: texts.forms.openAi },
        ]}
        disabled={saving.busy}
        onchange={(form: HelperForm) => choose(now.type, form)}
      />
    {/if}
    {#if sends}
      <Field
        label={texts.address}
        bind:value={() => now.address, (address: string) => (draft = { ...now, address })}
      />
      <Field
        label={texts.model}
        bind:value={() => now.model, (model: string) => (draft = { ...now, model })}
      />
    {/if}
    {#if now.type === "service"}
      <Field
        label={texts.key}
        type="password"
        bind:value={key}
        note={helper.view?.hasKey === true ? texts.keyKept : undefined}
      />
    {/if}
    {#if saving.problem !== null}<Trouble
        problem={saving.problem}
        onclose={() => (saving.problem = null)}
      />{/if}
    {#if sends}
      <div class="flex gap-2">
        <Button kind="main" disabled={!isChanged || saving.busy} onclick={save}>{t.settings.save}</Button>
        {#if now.type === "service" && helper.view?.hasKey === true}
          <Button kind="quiet" disabled={saving.busy} onclick={forget}>{texts.forgetKey}</Button>
        {/if}
      </div>
    {/if}
    <p class="text-text-2">{contacts}</p>
  {/if}
</section>
