<script setup lang="ts">
// GDB-style command console: same actions as the other views, from the keyboard, in a terminal (xterm.js, with its default appearance).
// xterm.js is loaded only when this view opens: it does not weigh on the emulator's startup.
import { useEventListener } from "@vueuse/core";
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { FitAddon } from "@xterm/addon-fit";
import { useI18n } from "vue-i18n";
import type { Terminal } from "@xterm/xterm";
import { useEmu } from "../../emulator.js";
import { runCommand } from "../../gdbConsole.js";
import { source, sourceLines } from "../../sourceStore.js";
import { ui } from "../../ui.js";
import { remember } from "../../util.js";
import type { Backend } from "../../gdbConsole.js";

const { t } = useI18n();
const emulator = useEmu();
const { state } = emulator;

/** The prompt, in green and bold (the `\x1b[…m` sequences are terminal colors). */
const PROMPT = "\x1b[1;32m(nwasabi)\x1b[0m ";
/** Width of the terminal in columns: wide enough that a line is never cut; beyond the screen, it scrolls. */
const COLS = 240;
const MIN_HEIGHT = 120;
/** Height of the area, set by the handle at the bottom right and kept from one visit to the next. */
const height = ref(remember.get("nwasabi.consoleHeight", 380));
let fit: FitAddon | null = null;
/** Background of the area (that of the terminal, so that the border has the same color). */
const background = ref("");
const host = ref<HTMLElement | null>(null);
const frame = ref<HTMLElement | null>(null);
const history: string[] = consoleHistory;
let term: Terminal | null = null;
let resize: ResizeObserver | null = null;
let disposed = false;
let line = "";
let cursor = 0;
let at = history.length;
let busy = false;

const backend: Backend = {
  request: (request) => emulator.quiet(request as never) as never,
  isRunning: () => state.running,
  loaded: () => state.loaded,
  resume: () => emulator.start() as Promise<void>,
  pause: () => emulator.stop(),
  refresh: () => emulator.bump(),
  sourceText: (path) => sourceLines(path),
  frame: { get: () => source.frame, set: (index) => void (source.frame = index) },
};

/** Writes text (the `\n` line ends become `\r\n`) and keeps it for the next time the view opens. */
function print(text: string, remember = true) {
  if (text.startsWith("Erreur")) text = `\x1b[31m${text}\x1b[0m`;
  if (remember) consoleLog.push(text);
  if (consoleLog.length > 1000) consoleLog.splice(0, consoleLog.length - 1000);
  term?.write(`${text.replace(/\r?\n/g, "\r\n")}\r\n`);
}

/** Redraws the line being typed, cursor in place. */
function redraw() {
  term?.write(`\r\x1b[2K${PROMPT}${line}`);
  if (cursor < line.length) term?.write(`\x1b[${line.length - cursor}D`);
}

async function submit() {
  const text = line.trim();
  term?.write("\r\n");
  line = "";
  cursor = 0;
  if (!text) return prompt();
  history.push(text);
  at = history.length;
  consoleLog.push(`${PROMPT}${text}`);
  busy = true;
  const out = await runCommand(text, backend);
  busy = false;
  if (disposed) return;
  for (const o of out) print(o);
  prompt();
}

function prompt() {
  term?.write(PROMPT);
}

function onData(data: string) {
  if (busy) return;
  switch (data) {
    case "\r":
      return void submit();
    case "\x7f":
      if (cursor > 0) {
        line = line.slice(0, cursor - 1) + line.slice(cursor);
        cursor--;
        redraw();
      }
      return;
    case "\x1b[A":
      if (at > 0) {
        line = history[--at] ?? "";
        cursor = line.length;
        redraw();
      }
      return;
    case "\x1b[B":
      line = at < history.length - 1 ? (history[++at] ?? "") : ((at = history.length), "");
      cursor = line.length;
      return redraw();
    case "\x1b[D":
      if (cursor > 0) {
        cursor--;
        term?.write("\x1b[D");
      }
      return;
    case "\x1b[C":
      if (cursor < line.length) {
        cursor++;
        term?.write("\x1b[C");
      }
      return;
    case "\x03":
      line = "";
      cursor = 0;
      term?.write("^C\r\n");
      return prompt();
  }
    // Typed or pasted text (without control characters).
  const text = data.replace(/[\x00-\x1f\x7f]/g, "");
  if (!text) return;
  line = line.slice(0, cursor) + text + line.slice(cursor);
  cursor += text.length;
  redraw();
}

/** The palettes of the Visual Studio Code terminals: "Dark+" and "Light+". */
const DARK = {
  background: "#1e1e1e", foreground: "#cccccc", cursor: "#aeafad", cursorAccent: "#1e1e1e", selectionBackground: "#264f78",
  black: "#000000", red: "#cd3131", green: "#0dbc79", yellow: "#e5e510", blue: "#2472c8", magenta: "#bc3fbc", cyan: "#11a8cd", white: "#e5e5e5",
  brightBlack: "#666666", brightRed: "#f14c4c", brightGreen: "#23d18b", brightYellow: "#f5f543", brightBlue: "#3b8eea", brightMagenta: "#d670d6", brightCyan: "#29b8db", brightWhite: "#e5e5e5",
};
const LIGHT = {
  background: "#ffffff", foreground: "#333333", cursor: "#000000", cursorAccent: "#ffffff", selectionBackground: "#add6ff",
  black: "#000000", red: "#cd3131", green: "#1b7f3b", yellow: "#949800", blue: "#0451a5", magenta: "#bc05bc", cyan: "#0598bc", white: "#555555",
  brightBlack: "#666666", brightRed: "#cd3131", brightGreen: "#1b7f3b", brightYellow: "#b5ba00", brightBlue: "#0451a5", brightMagenta: "#bc05bc", brightCyan: "#0598bc", brightWhite: "#a5a5a5",
};

/** The page's theme: the one chosen by the user, otherwise the system's. */
function colors() {
  const dark = ui.theme === "dark" || (ui.theme === "auto" && matchMedia("(prefers-color-scheme: dark)").matches);
  return dark ? DARK : LIGHT;
}

/** Adjusts the number of rows to the height of the area, without touching the columns. */
function fitRows() {
  const rows = fit?.proposeDimensions()?.rows;
  if (term && rows && rows !== term.rows) term.resize(COLS, rows);
}

/**
 * Copy and paste. With selected text, Ctrl + C (or Ctrl + Shift + C, or Cmd + C) copies it: without a selection, Ctrl + C remains
 * the interruption of the input. Ctrl + V and Ctrl + Shift + V paste (the browser gives the text to xterm). Ctrl + Shift + C must
 * not open the browser's tools.
 */
function onKey(event: KeyboardEvent): boolean {
  if (event.type !== "keydown") return true;
  const modifier = event.ctrlKey || event.metaKey;
  const key = event.key.toLowerCase();
  if (modifier && key === "c") {
    const selection = term?.getSelection() ?? "";
    if (selection) {
      void navigator.clipboard?.writeText(selection).catch(() => {});
      term?.clearSelection();
      event.preventDefault();
      return false;
    }
    if (event.shiftKey) {
      event.preventDefault();
      return false;
    }
    return true; // Ctrl + C without a selection: interruption (handled by onData)
  }
    // Paste: we let the browser do it, xterm receives the pasted text.
  if (modifier && key === "v") return false;
  return true;
}

async function open() {
  if (!host.value) return;
  const [{ Terminal }, { FitAddon }] = await Promise.all([import("@xterm/xterm"), import("@xterm/addon-fit"), import("@xterm/xterm/css/xterm.css")]);
  if (disposed || !host.value || term) return;
  term = new Terminal({ cols: COLS, rows: 22, cursorBlink: true, convertEol: false, scrollback: 2000, fontSize: 13, theme: colors() });
  fit = new FitAddon();
  term.loadAddon(fit);
  term.open(host.value);
  fitRows();
    // Only the height adapts to the area; the width stays at COLS columns (no line wrapping).
  resize = new ResizeObserver(() => {
    height.value = Math.max(MIN_HEIGHT, Math.round(frame.value?.getBoundingClientRect().height ?? height.value));
    fitRows();
  });
  if (frame.value) resize.observe(frame.value);
  term.onData(onData);
  term.attachCustomKeyEventHandler(onKey);
  if (!consoleLog.length) consoleLog.push(t("console.welcome"));
  for (const text of consoleLog) print(text, false);
  prompt();
  term.focus();
}

// The terminal opens as soon as there is an application (the area does not exist before).
onMounted(() => {
  background.value = colors().background;
  void openWhenLoaded();
});
watch(() => state.loaded, () => void openWhenLoaded());
async function openWhenLoaded() {
  await nextTick();
  if (state.loaded && !term) await open();
}
// The theme changes (user's choice or system setting): the terminal takes the page's colors again.
const media = matchMedia("(prefers-color-scheme: dark)");
const retheme = () =>
  void nextTick(() => {
    background.value = colors().background;
    if (term) term.options.theme = colors();
  });
watch(() => ui.theme, retheme);
useEventListener(media, "change", retheme);
onBeforeUnmount(() => {
  remember.set("nwasabi.consoleHeight", height.value);
  disposed = true;
  resize?.disconnect();
  term?.dispose();
  term = null;
});

const run = (text: string) => {
  if (busy) return;
  line = text;
  cursor = text.length;
  redraw();
  void submit();
};
const clear = () => {
  consoleLog.splice(0);
  term?.reset();
  prompt();
};
</script>

<script lang="ts">
// Outside the component: what the console has already displayed does not disappear when changing tab.
const consoleLog: string[] = [];
const consoleHistory: string[] = [];
</script>

<template>
  <div class="console">
    <p v-if="!state.loaded" class="empty muted">{{ t("debug.noApp") }}</p>
    <template v-else>
      <div ref="frame" class="frame" :style="{ height: height + 'px', background }"><div ref="host" class="terminal" role="log" :aria-label="t('console.label')" data-keep-keys /></div>
      <p class="muted small">{{ t("console.hint") }} <button class="link" @click="run('help')">{{ t("console.help") }}</button> · <button class="link" @click="clear">{{ t("console.clear") }}</button></p>
    </template>
  </div>
</template>

<style scoped>
.console { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; align-content: start; }
.empty { padding: 24px 8px; text-align: center; margin: 0; }
/* The area: its height is set with the handle at the bottom right; wider than the screen, it scrolls sideways (no line wrapping). */
.frame { min-width: 0; min-height: 120px; resize: vertical; overflow-x: auto; overflow-y: hidden; border: 1px solid var(--line); border-radius: 3px; }
.terminal { height: 100%; width: max-content; padding: 4px; }
.small { margin: 0; font-size: 12px; }
.link { border: none; background: none; padding: 0; color: var(--accent-strong); cursor: pointer; font: inherit; }
.link:hover { text-decoration: underline; }
</style>
