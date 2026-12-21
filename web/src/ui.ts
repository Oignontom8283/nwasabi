// Layout state, shared between the views (and remembered when useful).

import { inject, reactive, watch } from "vue";
import { remember } from "./util.js";

export type Theme = "auto" | "light" | "dark";
export type DebugView = "source" | "code" | "points" | "watch" | "console" | "profile" | "calls" | "gdb";
export const TABS = ["files", "memory", "structures", "keys", "settings", "debug", "trace"];

export const ui = reactive({
  /** Is the large side panel open? */
  panelOpen: remember.get("nwasabi.panelOpen", false),
  /** Width of the large panel, in pixels (adjusted to the window size by SidePanel). */
  panelWidth: remember.get("nwasabi.panelWidth", 0),
  /** Is the small info bar visible when the large panel is closed? */
  miniVisible: remember.get("nwasabi.miniVisible", true),
  tab: remember.get<string>("nwasabi.tab", "files"),
  /** Reload by itself what the server provides when the file changes on disk? */
  autoReload: remember.get("nwasabi.autoReload", false),
  /** Darken the screen according to the brightness set by the application (backlight)? */
  backlight: remember.get("nwasabi.backlight", true),
  /** Enlarged screen (without the calculator around it, but not full screen)? */
  large: remember.get("nwasabi.large", false),
  /** Screen in full screen? */
  fullscreen: false,
  /** Theme: "auto", "light" or "dark". */
  theme: remember.get<Theme>("nwasabi.theme", "auto"),
  /** Width and height of the window (tracked by the application). */
  winWidth: innerWidth,
  winHeight: innerHeight,
  /** Request for the Memory tab: address to show in the hex editor. */
  hexGoto: null as { address: number; length: number; seq: number } | null,
  /** Tool shown in the Debug tab. */
  debugView: remember.get<DebugView>("nwasabi.debugView", "code"),
  /** Request for the Debugger tab: address to show in the code. */
  debugGoto: null as { address: number; length: number; seq: number } | null,
  /** Request for the Structures tab: section to show. */
  structureGoto: null as { section: string; seq: number } | null,
});

watch(() => ui.panelOpen, (v) => remember.set("nwasabi.panelOpen", v));
// The width changes on every frame during a drag: we write to storage only once it settles.
let widthTimer: ReturnType<typeof setTimeout> | undefined;
watch(
  () => ui.panelWidth,
  (v) => {
    clearTimeout(widthTimer);
    widthTimer = setTimeout(() => remember.set("nwasabi.panelWidth", v), 300);
  },
);

/** Narrow screen (phone, tablet in portrait): the panel covers the calculator instead of sitting beside it. */
export const NARROW = 760;
export const isNarrow = () => ui.winWidth < NARROW;

/** Compact screen (phone, tablet in portrait): the top bar puts its settings in a menu and the panel opens with a button. */
export const COMPACT = 1000;
export const isCompact = () => ui.winWidth < COMPACT;

/** Phone held sideways: too short for the whole calculator, the screen alone takes the space (gestures replace the keys). */
export const isShort = () => ui.winHeight < 520 && ui.winWidth > ui.winHeight;

export const PANEL_MIN = 340;
export const PANEL_ROOM = 280; // width left for the calculator
/** Width of the large panel in pixels, adjusted to the window size. */
export function panelPixels() {
  if (isNarrow()) return ui.winWidth;
  const wanted = ui.panelWidth || Math.round(ui.winWidth / 2);
  return Math.max(PANEL_MIN, Math.min(wanted, ui.winWidth - PANEL_ROOM));
}
watch(() => ui.miniVisible, (v) => remember.set("nwasabi.miniVisible", v));
watch(() => ui.autoReload, (v) => remember.set("nwasabi.autoReload", v));
watch(() => ui.backlight, (v) => remember.set("nwasabi.backlight", v));
watch(() => ui.large, (v) => remember.set("nwasabi.large", v));
watch(() => ui.debugView, (v) => remember.set("nwasabi.debugView", v));
watch(() => ui.tab, (v) => remember.set("nwasabi.tab", v));
watch(
  () => ui.theme,
  (v) => {
    remember.set("nwasabi.theme", v);
    applyTheme(v);
  },
);

export function applyTheme(theme: Theme = ui.theme): void {
  const root = document.documentElement;
  if (theme === "auto") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", theme);
}

/** Goes to the Memory tab, at this address. */
/** Goes to the Memory tab, at this address; with `length` > 1, the range is selected in the hex editor. */
export function showInMemory(address: number, length = 1): void {
  ui.hexGoto = { address, length, seq: Date.now() };
  ui.tab = "memory";
  ui.panelOpen = true;
}

/** Goes to the Debugger tab, at this address. */
export function showInDebugger(address: number, length = 1): void {
  ui.debugGoto = { address, length, seq: Date.now() };
  ui.debugView = "code";
  ui.tab = "debug";
  ui.panelOpen = true;
}

/** Goes to the watchpoints view of the Debug tab (after setting one, for example). */
export function showWatchpoints(): void {
  ui.debugView = "watch";
  ui.tab = "debug";
  ui.panelOpen = true;
}

/** Goes to the breakpoints view of the Debug tab. */
export function showBreakpoints(): void {
  ui.debugView = "points";
  ui.tab = "debug";
  ui.panelOpen = true;
}

/** Goes to the Structures tab, at this section. */
export function showStructure(section: string): void {
  ui.structureGoto = { section, seq: Date.now() };
  ui.tab = "structures";
  ui.panelOpen = true;
}

/** Screen functions, registered by `ScreenView` (full screen, capture). */
export const screenApi = {
  toggleFullscreen: () => {},
  exitFullscreen: () => {},
  capture: () => {},
  copy: () => {},
  toggleRecording: () => {},
  toggleVideo: () => {},
};

/** Is a GIF being recorded? */
export const recording = reactive({ on: false, since: 0 });

/** Is a video of the screen being recorded? */
export const videoRecording = reactive({ on: false });

/** A small message that fades away ("State saved"...), shown at the bottom of the page. */
export const notice = reactive({ text: "", seq: 0 });
let noticeTimer: ReturnType<typeof setTimeout> | undefined;
export function notify(text: string, ms = 2200): void {
  notice.text = text;
  notice.seq++;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => (notice.text = ""), ms);
}

/** What the load menu can open: one file picker per kind of file. */
export type PickKind = "app" | "data" | "keys" | "state" | "files" | "flash";

/** The function that opens a file picker, provided by `App.vue`. */
export function usePick(): (which: PickKind) => void {
  const pick = inject<(which: PickKind) => void>("pick");
  if (!pick) throw new Error("`pick` not provided");
  return pick;
}
