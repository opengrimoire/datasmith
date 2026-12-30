<!--
  @component
  The choices for this computer.
-->
<script lang="ts">
  import Button from "../ui/Button.svelte";
  import Dialog from "../ui/Dialog.svelte";
  import Select from "../ui/Select.svelte";
  import HelperWay from "./HelperWay.svelte";
  import Licenses from "./Licenses.svelte";
  import { type Choice, type Language, type Theme, preferences } from "./preferences.svelte.ts";

  const { onclose }: { onclose: () => void } = $props();
  const t = $derived(preferences.t);
</script>

<Dialog title={t.settings.title} {onclose}>
  <div class="grid grid-cols-2 gap-4 pt-2 text-text">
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
    <HelperWay />
    <Licenses />
  </div>
  {#snippet actions()}<Button onclick={onclose}>{t.common.close}</Button>{/snippet}
</Dialog>
