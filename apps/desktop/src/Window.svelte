<!--
  @component
  Applies the language and the theme to the complete window.
-->
<script lang="ts">
  import type { Component } from "svelte";
  import { preferences } from "./lib/settings/preferences.svelte.ts";

  const { page: Page }: { page: Component } = $props();

  $effect(() => {
    document.documentElement.lang = preferences.shownLanguage;
    document.documentElement.dataset["theme"] = preferences.shownTheme;
  });
</script>

<Page />
