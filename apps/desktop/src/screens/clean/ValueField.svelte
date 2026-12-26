<!--
  @component
  A value of a column, as the table shows it. A text that is not a value of the column stays, with an example.
-->
<script lang="ts">
  import type { ColumnKind } from "../../lib/api/generated/commands.ts";
  import { unreadable, unreadableText } from "../../lib/project/condition.ts";
  import { preferences } from "../../lib/settings/preferences.svelte.ts";
  import { show, understand } from "../../lib/table/format.ts";
  import Field from "../../lib/ui/Field.svelte";

  interface Props {
    label: string;
    showLabel?: boolean;
    kind: ColumnKind;
    /** The value as the app keeps it, or a text that is none. */
    value: string;
    onchange: (value: string) => void;
  }

  const { label, showLabel = false, kind, value, onchange }: Props = $props();

  const EXAMPLES: Partial<Record<ColumnKind["type"], string>> = {
    integer: "12500",
    decimal: "1234.5",
    date: "2026-03-01",
    dateTime: "2026-03-01T08:30:00",
    time: "08:30:00",
  };

  const t = $derived(preferences.t);
  /** The last text of the person with its value. The field must not write the value in another form meanwhile. */
  let typed = $state.raw<{ text: string; value: string } | null>(null);
  let isHere = $state(false);
  const wrong = $derived(unreadableText(value));
  const text = $derived.by(() => {
    if (wrong !== null) return wrong;
    return typed?.value === value ? typed.text : show(value, kind, preferences.marks, t.values);
  });
  const example = $derived(show(EXAMPLES[kind.type] ?? "", kind, preferences.marks, t.values));

  function write(text: string): void {
    const value = text === "" ? "" : (understand(text, kind, preferences.marks) ?? unreadable(text));
    typed = { text, value };
    onchange(value);
  }
</script>

<Field
  {label}
  {showLabel}
  data
  value={text}
  problem={wrong !== null && !isHere ? t.forms.writeLike(example) : undefined}
  onfocus={() => (isHere = true)}
  onblur={() => (isHere = false)}
  oninput={(event: Event & { currentTarget: HTMLInputElement }) => write(event.currentTarget.value)}
/>
