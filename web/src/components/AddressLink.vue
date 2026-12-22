<script setup lang="ts">
// An address (or a range of addresses) that can be clicked. The click shows the memory; the right click offers the rest:
// seeing it in the hex editor or in the disassembled code, copying it, setting a breakpoint on it, watching it, bookmarking
// it. A range (more than one byte) is orange and is shown preselected.
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useEmu } from "../emulator.js";
import { addBookmark } from "../bookmarks.js";
import { addBreak } from "../pointsStore.js";
import { notify, showBreakpoints, showInDebugger, showInMemory, showWatchpoints } from "../ui.js";
import { hex0x } from "../util.js";
import { addWatch } from "../watchStore.js";
import ContextMenu from "./ContextMenu.vue";
import type { MenuItem } from "./ContextMenu.vue";

const props = withDefaults(
  defineProps<{
    address: number;
        /** Number of bytes: beyond 1, it is a range. */
    length?: number;
        /** Text in place of the address (a function name, for example). */
    label?: string;
        /** What a simple click does: the hex editor, or the disassembled code. */
    view?: "memory" | "code";
  }>(),
  { length: 1, label: "", view: "memory" },
);

const { t } = useI18n();
const emulator = useEmu();
const isRange = computed(() => props.length > 1);
const text = computed(() => props.label || hex0x(props.address));

const open = (view: "memory" | "code") => (view === "code" ? showInDebugger(props.address, props.length) : showInMemory(props.address, props.length));

const menu = ref<{ x: number; y: number; items: MenuItem[] } | null>(null);
async function copy(value: string) {
  try {
    await navigator.clipboard.writeText(value);
    notify(t("debug.menu.copied"));
  } catch {
    notify(t("debug.menu.copyFailed"));
  }
}
async function watch() {
  const failure = await addWatch(emulator, props.address, props.length, "write", false);
  if (failure) notify(failure);
  else showWatchpoints();
}
/** "Context menu" key or Shift + F10: opens the menu next to the link, like a right click. */
function menuKey(event: KeyboardEvent) {
  if (event.key !== "ContextMenu" && !(event.key === "F10" && event.shiftKey)) return;
  event.preventDefault();
  const box = (event.currentTarget as Element).getBoundingClientRect();
  openMenu({ clientX: box.left, clientY: box.bottom });
}
function openMenu(event: { clientX: number; clientY: number }) {
  menu.value = {
    x: event.clientX,
    y: event.clientY,
    items: [
      { label: t("link.inMemory"), action: () => open("memory") },
      { label: t("link.inCode"), action: () => open("code") },
      { separator: true },
      { label: isRange.value ? t("link.copyRange", { range: `${hex0x(props.address)}–${hex0x(props.address + props.length - 1)}` }) : t("debug.menu.copyAddress"), action: () => void copy(isRange.value ? `${hex0x(props.address)}-${hex0x(props.address + props.length - 1)}` : hex0x(props.address, 8)) },
      { label: t("link.break"), action: () => void addBreak(emulator, props.address & ~1).then(() => showBreakpoints()) },
      { label: t("link.watch"), action: () => void watch() },
      { label: t("link.bookmark"), action: () => notify(addBookmark(props.address, props.length) ? t("bookmarks.added", { address: hex0x(props.address) }) : t("bookmarks.noApp")) },
    ],
  };
}
</script>

<template>
  <button
    class="address-link mono"
    :class="{ range: isRange }"
    :title="`${isRange ? t('link.rangeHint', { n: length }, length) + '\n' : ''}${t(view === 'code' ? 'link.hintCode' : 'link.hintMemory')}`"
    aria-haspopup="menu"
    @click="open(view)"
    @contextmenu.prevent.stop="openMenu"
    @keydown="menuKey"
  >{{ text }}<span v-if="isRange" class="size">+{{ length }}</span></button>
  <ContextMenu v-if="menu" :items="menu.items" :x="menu.x" :y="menu.y" @close="menu = null" />
</template>

<style scoped>
.address-link { border: none; background: none; padding: 0; font: inherit; text-align: left; color: var(--accent-strong); cursor: pointer; }
.address-link:hover { text-decoration: underline; }
/* A range stands out from single addresses: orange, with its size. */
.address-link.range { color: var(--warn); }
.size { margin-left: 4px; font-size: 0.85em; padding: 0 4px; border: 1px solid currentColor; border-radius: 6px; opacity: 0.85; }
</style>
