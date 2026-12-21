<script setup lang="ts">
// A field that shows a memory value and changes it: you type, Enter writes it, Esc cancels. While typing, the
// value read again does not replace the text. It is used wherever a value is edited in place (value search, bookmarks...):
// the parent reads and writes memory, the field only handles the input.
import { computed, ref } from "vue";
import { formatValue, parseValue } from "../scan.js";
import type { ScanType } from "../scan.js";

const props = defineProps<{
    /** Current value (`null`: unreadable). */
  value: number | null;
  type: ScanType;
  disabled?: boolean;
  label?: string;
}>();
const emit = defineEmits<{
  /** The typed value is valid: to write. */
  commit: [value: number];
  /** What was typed is not a value of this type. */
  invalid: [text: string];
}>();

const draft = ref<string | null>(null);
const shown = computed(() => draft.value ?? (props.value === null ? "" : formatValue(props.value, props.type)));

function submit(field: HTMLInputElement) {
  const text = draft.value ?? field.value;
  draft.value = null;
  field.blur();
  const parsed = parseValue(text, props.type);
  if (parsed === null) emit("invalid", text);
  else emit("commit", parsed);
}
</script>

<template>
  <input
    class="value-field mono"
    :value="shown"
    :disabled="disabled"
    :aria-label="label"
    data-keep-keys
    spellcheck="false"
    @focus="draft = shown"
    @input="(e: Event) => (draft = (e.target as HTMLInputElement).value)"
    @blur="draft = null"
    @keydown.enter.prevent="(e: KeyboardEvent) => submit(e.target as HTMLInputElement)"
    @keydown.esc.prevent="(e: KeyboardEvent) => (e.target as HTMLInputElement).blur()"
  />
</template>

<style scoped>
.value-field { min-width: 0; width: 100%; height: 22px; padding: 0 5px; }
</style>
