<!--
  @component
  The Postgres server that gets the tables. The form tries the connection before the project uses it.
-->
<script lang="ts">
  import { call } from "../../lib/api/client.ts";
  import type { ProtectionChoice, ServerView } from "../../lib/api/generated/commands.ts";
  import { workbench } from "../../lib/project/workbench.svelte.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { problemText } from "../../lib/text/problem.ts";
  import { Attempt } from "../../lib/ui/attempt.svelte.ts";
  import Button from "../../lib/ui/Button.svelte";
  import Field from "../../lib/ui/Field.svelte";
  import Select from "../../lib/ui/Select.svelte";

  import { portOf } from "./server.ts";

  interface Props {
    /** The server of the project, or `null` before somebody chose one. */
    server: ServerView | null;
    onclose: () => void;
  }

  const { server, onclose }: Props = $props();

  const PROTECTIONS: readonly ProtectionChoice[] = ["checked", "unchecked", "off"];
  const PORT = 5432;
  /** The problems that a file with the authority of the server can solve, or that it causes. */
  const OF_AUTHORITY: readonly string[] = ["authority", "authorityFile"];

  // The form starts from the server and then belongs to the person.
  // svelte-ignore state_referenced_locally
  const first = server;
  let host = $state(first?.host ?? "");
  let port = $state(String(first?.port ?? PORT));
  let database = $state(first?.database ?? "");
  let schema = $state(first?.schema ?? "public");
  let user = $state(first?.user ?? "");
  let password = $state("");
  let protection = $state<ProtectionChoice>(first?.protection ?? "checked");
  let authority = $state(first?.authority ?? "");

  const t = $derived(preferences.t);
  const texts = $derived(t.database.server);
  const connecting = new Attempt();
  const protections = $derived(PROTECTIONS.map((value) => ({ value, ...texts.protections[value] })));
  const number = $derived(portOf(port));
  const isComplete = $derived(
    number !== null && [host, database, schema, user].every((text) => text.trim() !== ""),
  );
  /** Most servers need no file, so the field waits until one is necessary. */
  const needsAuthority = $derived(
    protection === "checked" &&
      (authority !== "" ||
        (connecting.problem?.code === "connection" && OF_AUTHORITY.includes(connecting.problem.why))),
  );

  async function connect(): Promise<void> {
    if (number === null || !isComplete) return;
    const input = {
      host,
      port: number,
      database,
      schema,
      user,
      protection,
      authority: protection === "checked" && authority.trim() !== "" ? authority.trim() : null,
      // Without a new password the app uses the one that it has.
      password: password === "" ? null : password,
    };
    const works = await connecting.run(async () => {
      await call("use_server", input);
      await workbench.refresh();
    });
    if (works) onclose();
  }
</script>

<form
  class="flex max-w-xl flex-col gap-3 pt-2 pb-3"
  onsubmit={(event) => {
    event.preventDefault();
    void connect();
  }}
>
  <div class="grid grid-cols-[1fr_7rem] gap-3">
    <Field label={texts.host} bind:value={host} data disabled={connecting.busy} />
    <Field
      label={texts.port}
      bind:value={port}
      data
      inputmode="numeric"
      problem={number === null ? texts.badPort : undefined}
      disabled={connecting.busy}
    />
  </div>
  <div class="grid grid-cols-2 gap-3">
    <Field label={texts.database} bind:value={database} data disabled={connecting.busy} />
    <Field label={texts.schema} bind:value={schema} data note={texts.schemaNote} disabled={connecting.busy} />
    <Field label={texts.user} bind:value={user} data disabled={connecting.busy} />
    <Field
      label={texts.password}
      bind:value={password}
      type="password"
      autocomplete="new-password"
      note={first?.hasPassword === true ? texts.passwordKept : texts.passwordNote}
      disabled={connecting.busy}
    />
  </div>
  <div class="flex flex-wrap items-center gap-x-2">
    <span class="text-text-2">{texts.protection}</span>
    <Select
      label={texts.protection}
      showLabel={false}
      inline
      value={protection}
      options={protections}
      onchange={(value: ProtectionChoice) => (protection = value)}
    />
  </div>
  {#if needsAuthority}
    <Field label={texts.authority} bind:value={authority} data disabled={connecting.busy} />
  {/if}
  {#if connecting.problem !== null}
    <p role="alert" class="text-danger">{problemText(t, connecting.problem)}</p>
  {/if}
  <div class="flex items-center gap-2">
    <Button type="submit" disabled={!isComplete || connecting.busy}>
      {connecting.busy ? texts.connecting : texts.connect}
    </Button>
    {#if server !== null}
      <Button kind="quiet" disabled={connecting.busy} onclick={onclose}>{t.common.cancel}</Button>
    {/if}
  </div>
</form>
