<script setup lang="ts">
import { useEventListener } from "@vueuse/core";
import { computed, onBeforeUnmount, onMounted, provide, ref, watch as watchValue } from "vue";
import { useI18n } from "vue-i18n";
import { KeyMap } from "@nwasabi/js";
import CalculatorSvg from "./components/CalculatorSvg.vue";
import AboutWindow from "./components/AboutWindow.vue";
import InfoWindow from "./components/InfoWindow.vue";
import FaultWindow from "./components/FaultWindow.vue";
import ShortcutsWindow from "./components/ShortcutsWindow.vue";
import CommandPalette from "./components/CommandPalette.vue";
import type { Command } from "./components/CommandPalette.vue";
import DialogHost from "./components/DialogHost.vue";
import Icon from "./components/Icon.vue";
import MiniBar from "./components/MiniBar.vue";
import SidePanel from "./components/SidePanel.vue";
import TopBar from "./components/TopBar.vue";
import { confirmDialog } from "./dialogs.js";
import { useEmulator } from "./emulator.js";
import { Base64Error, baseOf, bytesName, FetchError, launchBytes, launchFirmware, launchModel, launchParams, launchText, resolveLinks, sourceOf } from "./launch.js";
import { attachPersistence, disableKeeping, enableKeeping, keep, needsAnswer } from "./persist.js";
import { baseline, fetchPart, reload, server, stop as stopWatching, watch } from "./serverLink.js";
import type { Part } from "./serverLink.js";
import { applyTheme, isCompact, isNarrow, notice, panelPixels, recording, screenApi, TABS, ui, videoRecording } from "./ui.js";
import { loadAppKeymap } from "./appKeymaps.js";
import { recentBytes, refreshRecent, rememberApp } from "./recent.js";
import { quickLoad, quickSave, refreshQuick } from "./quicksave.js";
import { SHORTCUTS, keyed, shortcutOf } from "./shortcuts.js";
import type { ShortcutId } from "./shortcuts.js";
import type { PickKind } from "./ui.js";
import { readBytes } from "./util.js";

const { t } = useI18n();
const emulator = useEmulator();
provide("emulator", emulator);
const { state } = emulator;

let dataBytes: Uint8Array | null = null;
/** The key mapping in effect is that of an application; the general mapping is to be restored afterwards. */
let appMap = false;
let generalMap: KeyMap | null = null;
let lastApp: { bytes: Uint8Array; name: string } | null = null;
/** The bytes to place in flash next to the application (`.nfd` document), if any. */
let flashDoc: unknown = null;

// ---- what is loaded ----------------------------------------------------------------------------

function fail(message: string) {
  state.error = message;
}

async function loadApp(bytes: Uint8Array, name: string) {
  lastApp = { bytes, name };
    // The application's own mapping, if there is one; when leaving it we go back to the general mapping.
  const own = loadAppKeymap(name);
  if (own) {
    if (!appMap) generalMap = emulator.keymap();
    appMap = true;
    emulator.setKeyMap(own);
  } else if (appMap) {
    appMap = false;
    emulator.setKeyMap(generalMap ?? KeyMap.default());
  }
  await emulator.load(bytes, name, dataBytes, flashDoc);
  if (keep.enabled) void rememberApp(name, bytes);
}

async function openRecent(name: string) {
  const bytes = await recentBytes(name);
  if (bytes) await loadApp(bytes, name);
  else fail(t("errors.recent", { name }));
}

async function loadData(bytes: Uint8Array, name: string) {
  dataBytes = bytes;
  if (lastApp) await emulator.load(lastApp.bytes, lastApp.name, dataBytes, flashDoc);
}

/** Bytes to place in flash (`.nfd` file); the loaded application is restarted with them. */
async function loadFlashText(text: string, source: string, base?: string): Promise<boolean> {
  const document = await readDocument(text, source, base);
  if (!document) return false;
  flashDoc = document;
  state.error = "";
  if (lastApp) await emulator.load(lastApp.bytes, lastApp.name, dataBytes, flashDoc);
  return !state.error;
}

function loadKeymapText(text: string, source: string): boolean {
  try {
    emulator.setKeyMap(KeyMap.parse(text));
        // A mapping loaded by hand becomes the general mapping: it will not be replaced by an older one when changing application.
    appMap = false;
    generalMap = null;
    state.error = "";
    return true;
  } catch (error) {
    fail(t("errors.keymap", { source, message: (error as Error).message }));
    return false;
  }
}

function parseJson(text: string, source: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    fail(t("errors.json", { source }));
    return null;
  }
}

/** A JSON document, its `"link:…"` links followed (relative to `base`, the page by default); `null` after a displayed error. */
async function readDocument(text: string, source: string, base?: string): Promise<unknown> {
  const document = parseJson(text, source);
  if (!document) return null;
  try {
    return await resolveLinks(document, base);
  } catch (error) {
    fail(describe(error));
    return null;
  }
}

async function loadStateText(text: string, source: string, base?: string): Promise<boolean> {
  const document = await readDocument(text, source, base);
  if (!document) return false;
  const ok = (await emulator.restore(document)) ?? false;
  if (ok) {
    lastApp = null; // the dump carries its application; "Restart" takes it back from the player
    state.error = "";
  }
  return ok;
}

async function loadFilesText(text: string, source: string, base?: string): Promise<boolean> {
  const document = await readDocument(text, source, base);
  if (!document) return false;
  const reply = await emulator.call({ cmd: "fs_import", nfs: document, replace: true });
  if (reply.ok) {
    state.error = "";
    emulator.bump();
  }
  return reply.ok;
}

/** Loads a file according to its extension. */
async function openFile(file: File): Promise<unknown> {
  const name = file.name;
  const ext = name.slice(name.lastIndexOf(".") + 1).toLowerCase();
  if (ext === "nwa") return loadApp(await readBytes(file), name);
  if (ext === "nmk") return loadKeymapText(await file.text(), name);
  if (ext === "nds") return loadStateText(await file.text(), name);
  if (ext === "nfs") return loadFilesText(await file.text(), name);
  if (ext === "nfd") return loadFlashText(await file.text(), name);
    // The application expects external data: any other file is some.
  if (state.needsData) return loadData(await readBytes(file), name);
  fail(t("errors.unknownFile", { name }));
}

const choose = (which: string) => (event: Event) => {
  const input = event.target as HTMLInputElement;
  const files = [...(input.files ?? [])];
  input.value = "";
  const first = files[0];
  if (which === "data" && first) readBytes(first).then((bytes) => loadData(bytes, first.name));
  else for (const file of files) openFile(file);
};

function onDrop(event: DragEvent) {
  for (const file of event.dataTransfer?.files ?? []) openFile(file);
}

// ---- page address and server -----------------------------------------------------------------

function describe(error: unknown): string {
  if (error instanceof Base64Error) return t("errors.base64", { param: error.param });
  if (!(error instanceof FetchError)) return (error as Error).message;
  if (error.reason === "network") return t("errors.fetchNetwork", { url: error.url });
  return t("errors.fetchHttp", { url: error.url, status: error.reason.slice(5) });
}

async function loadFromAddress() {
  const params = launchParams();
  const model = launchModel();
  const firmware = launchFirmware();
  try {
    if ((model && model !== state.model) || (firmware && firmware !== state.firmware)) {
      await emulator.changeModel(model ?? state.model, firmware ?? state.firmware);
    }
    if (params.flash) flashDoc = await readDocument(await launchText("flash", params.flash), sourceOf("flash", params.flash), baseOf(params.flash));
    if (params.data) await loadData(await launchBytes("data", params.data), bytesName(params.data, "data.bin"));
    if (params.nds) await loadStateText(await launchText("nds", params.nds), sourceOf("nds", params.nds), baseOf(params.nds));
    else if (params.nwa) await loadApp(await launchBytes("nwa", params.nwa), bytesName(params.nwa, "application.nwa"));
    if (params.nfs) await loadFilesText(await launchText("nfs", params.nfs), sourceOf("nfs", params.nfs), baseOf(params.nfs));
    if (params.nmk) loadKeymapText(await launchText("nmk", params.nmk), sourceOf("nmk", params.nmk));
  } catch (error) {
    fail(describe(error));
  }
}

const decode = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/** The server's application (`--nwa`, `--data`); `initial`: first load, which also sets the model. */
async function serverApp(initial: boolean) {
  const got = await fetchPart("__nwasabi/preload");
  if (got && "error" in got) return fail(got.error);
  const preload = got ? await got.reply.json() : null;
  if (!preload) return;
  if (initial) {
    await emulator.changeModel(preload.model, preload.firmware ?? state.firmware);
  }
  dataBytes = preload.data ? decode(preload.data) : null;
  await loadApp(decode(preload.nwa), preload.name);
}

/** A part of what the server provides: the application, the `.nfd` flash bytes, the `.nmk` mapping, the `.nfs` files or the `.nds` state. */
async function serverPart(part: Part) {
  if (part === "app") return serverApp(false);
  const got = await fetchPart(`__nwasabi/${part}`);
  if (!got) return;
  if ("error" in got) return fail(got.error);
  const text = await got.reply.text();
  const source = t("errors.fromServer");
  if (part === "nds") await loadStateText(text, source);
  else if (part === "flash") await loadFlashText(text, source);
  else if (part === "nfs") await loadFilesText(text, source);
  else loadKeymapText(text, source);
}

/** What the `nwasabi` server preloads (`--nwa`, `--flash`, `--nmk`, `--nfs`, `--nds`); a page hosted elsewhere has nothing. */
async function loadFromServer() {
  await baseline();
  // With `--gdb`, the server has already loaded the app, its flash data, the state and the files: only the key mapping
  // (which lives in the page) is loaded here, and a page that opens restarts nothing.
  if (!state.server) {
    await serverPart("flash"); // before the application: it starts with it
    await serverApp(true);
    for (const part of ["nds", "nfs"] as const) await serverPart(part);
  }
  await serverPart("nmk");
  // With `--gdb --auto-reload`, the server reloads the app itself (even with the tab hidden): the page leaves it alone.
  const byServer = (part: Part) => state.server && server.autoReload && (part === "app" || part === "flash");
  watch((part) => (byServer(part) ? undefined : serverPart(part)), () => ui.autoReload || server.autoReload);
}

// ---- global keyboard, full screen, hidden tab -----------------------------------------------------

// In full screen, Space exits and is never given to the application (even if it is in the mapping).
/** Does what the shortcut says; returns false if there is nothing to do (then the key keeps its usual effect). */
function runShortcut(id: ShortcutId): boolean {
  const loaded = state.loaded;
  switch (id) {
    case "quickSave": void quickSave(emulator, { saved: t("quick.saved"), failed: t("quick.failed") }); return true;
    case "quickLoad": void quickLoad(emulator, { loaded: t("quick.loaded"), none: t("quick.none"), failed: t("quick.failed") }); return true;
    case "reload": if (!server.stale.length) return false; reload(); return true;
    case "toggleRun": if (!loaded) return false; void (state.running ? emulator.stop() : emulator.start()); return true;
    case "frame": if (!loaded || state.running) return false; void emulator.stepFrame(); return true;
    case "restart": if (!loaded) return false; void emulator.restart(); return true;
    case "capture": if (!loaded) return false; screenApi.capture(); return true;
    case "copy": if (!loaded) return false; screenApi.copy(); return true;
    case "gif": if (!loaded) return false; screenApi.toggleRecording(); return true;
    case "video": if (!loaded) return false; screenApi.toggleVideo(); return true;
    case "fullscreen": if (!loaded) return false; screenApi.toggleFullscreen(); return true;
    case "large": ui.large = !ui.large; return true;
    case "panel": ui.panelOpen = !ui.panelOpen; return true;
    default: return false;
  }
}

function onKeyCapture(event: KeyboardEvent) {
    // Ctrl + K (or Cmd + K) opens the command palette.
  if ((event.ctrlKey || event.metaKey) && event.code === "KeyK") {
    event.preventDefault();
    if (event.type === "keydown") palette.value = !palette.value;
    return;
  }
    // "?" opens the shortcuts list (except in an input field or on the calculator).
  if (event.key === "?" && event.type === "keydown" && !event.altKey && !event.ctrlKey && !(event.target as Element | null)?.closest?.("input, textarea, select, [contenteditable], [data-calc-key], [data-keep-keys]")) {
    event.preventDefault();
    shortcutsOpen.value = !shortcutsOpen.value;
    return;
  }
    // The Ctrl + key shortcuts (see `shortcuts.ts`).
  const shortcut = event.type === "keydown" ? shortcutOf(event) : null;
  if (shortcut && runShortcut(shortcut)) {
        // The key must not also press the calculator key it represents.
    event.preventDefault();
    event.stopPropagation();
    return;
  }
  if (event.code === "Space" && document.fullscreenElement) {
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "keydown") screenApi.exitFullscreen();
  }
}

// When the tab is hidden, the browser suspends the animation: we pause the simulation so that
// the application does not see time pass, and resume it on return (unless it was already
// paused). This is a decision of this interface, not of the library.
let pausedByTab = false;
function onVisibility() {
  if (state.server) return; // run by the server (`--gdb`): it keeps its pace, a debugger may be driving it
  if (document.hidden) {
    pausedByTab = state.running;
    if (pausedByTab) emulator.stop();
  } else if (pausedByTab) {
    pausedByTab = false;
    emulator.start();
  }
}

let detachKeyboard = () => {};
const onResize = () => {
  ui.winWidth = innerWidth;
  ui.winHeight = innerHeight;
};
// The page-wide listeners: `useEventListener` removes them by itself when the component disappears.
useEventListener(window, "resize", onResize);
useEventListener(window, "keydown", onKeyCapture, true);
useEventListener(window, "keyup", onKeyCapture, true);
useEventListener(document, "visibilitychange", onVisibility);
onMounted(async () => {
  applyTheme();
  await emulator.init();
  attachPersistence(emulator);
  void refreshQuick();
  void refreshRecent();
    // Input fields, lists, editors and calculator keys keep the keyboard for themselves.
  detachKeyboard = emulator.attachKeyboard(window, (e) =>
    !!(e.target as Element | null)?.closest?.("input, textarea, select, [contenteditable], dialog, [data-calc-key], [data-keep-keys]"),
  );
  await loadFromServer();
  await loadFromAddress();
    // First visit: the site asks whether it may keep the calculator's files in this browser.
  if (needsAnswer()) {
    const yes = await confirmDialog(t("keepPrompt.message"), { title: t("keepPrompt.title"), accept: t("keepPrompt.accept"), cancel: t("keepPrompt.decline") });
    if (yes) await enableKeeping();
    else disableKeeping();
  }
});
onBeforeUnmount(() => {
  detachKeyboard();
  stopWatching();
  emulator.stop();
});

const stageStyle = computed(() => ({ right: ui.panelOpen && !isNarrow() ? `${panelPixels()}px` : "0px" }));

// The browser tab's title carries the application's name: the right one can be found among several tabs.
watchValue(
  () => (state.loaded && state.appName ? `${state.appName} — Nwasabi` : "Nwasabi"),
  (title) => (document.title = title),
  { immediate: true },
);

const palette = ref(false);
const shortcutsOpen = ref(false);
// The fault window opens on each new stop on a fault (and not when the same stop is reopened).
const faultOpen = ref(false);
watchValue(
  () => state.stop,
  (stop) => {
    if (stop?.kind === "fault" && !state.running) faultOpen.value = true;
    else if (stop?.kind !== "fault") faultOpen.value = false;
  },
);
const commands = computed((): Command[] => {
  const loaded = state.loaded;
  const go = (tab: string) => () => {
    ui.tab = tab;
    ui.panelOpen = true;
  };
  return [
    { id: "open-app", label: t("palette.openApp"), run: () => pick("app") },
    { id: "open-data", label: t("palette.openData"), run: () => pick("data") },
    { id: "open-state", label: t("palette.openState"), run: () => pick("state") },
    { id: "open-keys", label: t("palette.openKeys"), run: () => pick("keys") },
    { id: "open-files", label: t("palette.openFiles"), run: () => pick("files") },
    { id: "open-flash", label: t("palette.openFlash"), run: () => pick("flash") },
    { id: "pause", label: t("palette.pause"), shortcut: SHORTCUTS.toggleRun, enabled: loaded && state.running, run: () => emulator.stop() },
    { id: "resume", label: t("palette.resume"), shortcut: SHORTCUTS.toggleRun, enabled: loaded && !state.running, run: () => emulator.start() },
    { id: "restart", label: t("palette.restart"), shortcut: SHORTCUTS.restart, enabled: loaded, run: () => void emulator.restart() },
    { id: "frame", label: t("palette.frame"), shortcut: SHORTCUTS.frame, enabled: loaded && !state.running, run: () => void emulator.stepFrame() },
    { id: "capture", label: t("palette.capture"), shortcut: SHORTCUTS.capture, enabled: loaded, run: () => screenApi.capture() },
    { id: "copy", label: t("palette.copy"), shortcut: SHORTCUTS.copy, enabled: loaded, run: () => screenApi.copy() },
    { id: "gif", label: recording.on ? t("palette.gifStop") : t("palette.gif"), enabled: loaded, shortcut: SHORTCUTS.gif, run: () => screenApi.toggleRecording() },
    { id: "video", label: videoRecording.on ? t("palette.videoStop") : t("palette.video"), enabled: loaded, shortcut: SHORTCUTS.video, run: () => screenApi.toggleVideo() },
    { id: "fullscreen", label: t("palette.fullscreen"), shortcut: SHORTCUTS.fullscreen, enabled: loaded, run: () => screenApi.toggleFullscreen() },
    { id: "quick-save", label: t("palette.quickSave"), shortcut: SHORTCUTS.quickSave, enabled: loaded, run: () => void quickSave(emulator, { saved: t("quick.saved"), failed: t("quick.failed") }) },
    { id: "quick-load", label: t("palette.quickLoad"), shortcut: SHORTCUTS.quickLoad, run: () => void quickLoad(emulator, { loaded: t("quick.loaded"), none: t("quick.none"), failed: t("quick.failed") }) },
    { id: "panel", label: ui.panelOpen ? t("palette.panelClose") : t("palette.panelOpen"), shortcut: SHORTCUTS.panel, run: () => (ui.panelOpen = !ui.panelOpen) },
    ...TABS.map((id) => ({ id: `tab-${id}`, label: t("palette.goTab", { tab: t(`tabs.${id}`) }), run: go(id) })),
    { id: "shortcuts", label: t("palette.shortcuts"), shortcut: "?", run: () => (shortcutsOpen.value = true) },
    { id: "theme", label: t("palette.theme"), run: () => (ui.theme = ui.theme === "dark" ? "light" : "dark") },
  ];
});
const about = ref(false);
const info = ref(false);
const input_app = ref<HTMLInputElement | null>(null);
const input_data = ref<HTMLInputElement | null>(null);
const input_keys = ref<HTMLInputElement | null>(null);
const input_state = ref<HTMLInputElement | null>(null);
const input_files = ref<HTMLInputElement | null>(null);
const input_flash = ref<HTMLInputElement | null>(null);
const pickers: Record<PickKind, typeof input_app> = { app: input_app, data: input_data, keys: input_keys, state: input_state, files: input_files, flash: input_flash };
const pick = (which: PickKind) => pickers[which].value?.click();
provide("pick", pick);
</script>

<template>
  <div class="app" @dragover.prevent @drop.prevent="onDrop">
    <TopBar @pick="pick" @recent="openRecent" @about="about = !about" @info="info = !info" />
    <input ref="input_app" type="file" accept=".nwa" hidden @change="choose('app')($event)" />
    <input ref="input_data" type="file" hidden @change="choose('data')($event)" />
    <input ref="input_keys" type="file" accept=".nmk,application/json" hidden @change="choose('keys')($event)" />
    <input ref="input_state" type="file" accept=".nds,application/json" hidden @change="choose('state')($event)" />
    <input ref="input_files" type="file" accept=".nfs,application/json" hidden @change="choose('files')($event)" />
    <input ref="input_flash" type="file" accept=".nfd,application/json" hidden @change="choose('flash')($event)" />

    <main class="workspace">
      <div class="stage" :style="stageStyle">
        <div class="fit"><CalculatorSvg mode="play" /></div>
      </div>
      <SidePanel v-show="ui.panelOpen" />
      <template v-if="!ui.panelOpen">
        <button v-if="isCompact()" class="tools-fab" :title="keyed(t('mini.openPanel'), 'panel')" @click="ui.panelOpen = true"><Icon name="panel" :size="16" /> {{ t("mini.tools") }}</button>
        <MiniBar v-else-if="ui.miniVisible" />
        <button v-else class="peek icon" :title="t('mini.showHint')" :aria-label="t('mini.showHint')" @click="ui.miniVisible = true"><Icon name="left" /></button>
      </template>
    </main>

    <div v-if="state.error" class="toast" role="alert">
      <span>{{ state.error }}</span>
      <button class="icon" :aria-label="t('common.dismiss')" @click="state.error = ''"><Icon name="close" /></button>
    </div>
    <div v-if="notice.text" class="notice" role="status">{{ notice.text }}</div>
    <p class="sr-only" role="status" aria-live="polite">{{ state.running ? t("mini.states.running") : t("mini.states.paused") }}</p>
    <AboutWindow v-if="about" @close="about = false" />
    <InfoWindow v-if="info" @close="info = false" />
    <FaultWindow v-if="faultOpen" @close="faultOpen = false" />
    <ShortcutsWindow v-if="shortcutsOpen" @close="shortcutsOpen = false" />
    <CommandPalette v-if="palette" :commands="commands" @close="palette = false" />
    <DialogHost />
  </div>
</template>

<style scoped>
.app { height: 100%; display: flex; flex-direction: column; }
.workspace { position: relative; flex: 1; min-height: 0; overflow: hidden; }
/* The calculator is centered in the remaining area: the whole width when the large panel is closed. */
.stage { position: absolute; left: 0; top: 0; bottom: 0; padding: 10px; }
.fit { width: 100%; height: 100%; container-type: size; display: grid; place-items: center; }
.tools-fab { position: absolute; right: 12px; bottom: 12px; z-index: 10; box-shadow: var(--shadow); }
.peek { position: absolute; right: 0; top: 14px; border-radius: 8px 0 0 8px; z-index: 10; }
.notice { position: fixed; left: 50%; bottom: 18px; transform: translateX(-50%); z-index: 50; padding: 6px 14px; border-radius: 8px; background: var(--text); color: var(--surface); box-shadow: var(--shadow); font-size: 13px; }
.toast {
  position: fixed; left: 50%; bottom: 18px; transform: translateX(-50%); max-width: min(640px, 92vw); display: flex; gap: 10px; align-items: center;
  background: var(--surface); color: var(--danger); border: 1px solid var(--danger); border-radius: 10px; padding: 8px 12px; box-shadow: var(--shadow); z-index: 50;
}
</style>
