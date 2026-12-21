// The interface's keyboard shortcuts: a single place for the displayed names (tooltips, command palette) and for the
// keys that `App.vue` listens to.

import { matchKeybindingPress, parseKeybinding } from "tinykeys";
import type { KeybindingPress } from "tinykeys";
import { i18n } from "./i18n.js";

export type ShortcutId = "toggleRun" | "frame" | "restart" | "capture" | "copy" | "gif" | "video" | "fullscreen" | "large" | "panel" | "quickSave" | "quickLoad" | "reload" | "palette";

/** Displayed name of each shortcut. Ctrl (Cmd on Mac): combinations that browsers let us intercept, without touching Ctrl + C, V, X, A or the reserved keys (Ctrl + N, T, W). */
export const SHORTCUTS: Record<ShortcutId, string> = {
  toggleRun: "Ctrl + Space",
  frame: "Ctrl + .",
  restart: "Ctrl + Shift + Space",
  capture: "Ctrl + E",
  copy: "Ctrl + Shift + E",
  gif: "Ctrl + G",
  video: "Ctrl + Shift + G",
  fullscreen: "Ctrl + Enter",
  large: "Ctrl + B",
  panel: "Ctrl + J",
  quickSave: "Ctrl + S",
  quickLoad: "Ctrl + O",
  reload: "Ctrl + R",
  palette: "Ctrl + K",
};

/** A key combination written with English key names, in the UI's language (`keyNames` in the language files). */
export const keyText = (keys: string): string => keys.replace(/\b(Shift|Space|Enter|Esc)\b/g, (name) => i18n.global.t(`keyNames.${name.toLowerCase()}`));

/** Adds the shortcut to a tooltip: "Resumes the simulation. (Alt + P)". */
export const keyed = (text: string, id: ShortcutId): string => `${text} (${keyText(SHORTCUTS[id])})`;

/**
 * The recognized combinations, in `tinykeys` syntax: Ctrl (or Cmd) + key, and the old Alt + key combinations
 * (some browsers keep this or that Ctrl combination for themselves). Keys are identified by their position
 * (`KeyE`, `Space`...): they do not depend on the keyboard layout. The modifiers must be exactly the ones
 * requested (Ctrl + Shift + S is not Ctrl + S).
 */
const BINDINGS: Array<[ShortcutId, string[]]> = [
  ["toggleRun", ["Control+Space", "Meta+Space", "Alt+KeyP"]],
  ["restart", ["Control+Shift+Space", "Meta+Shift+Space", "Alt+Shift+KeyR"]],
  ["frame", ["Control+Period", "Meta+Period", "Alt+KeyN"]],
  ["capture", ["Control+KeyE", "Meta+KeyE", "Alt+KeyC"]],
  ["copy", ["Control+Shift+KeyE", "Meta+Shift+KeyE", "Alt+Shift+KeyC"]],
  ["gif", ["Control+KeyG", "Meta+KeyG", "Alt+KeyG"]],
  ["video", ["Control+Shift+KeyG", "Meta+Shift+KeyG", "Alt+Shift+KeyG"]],
  ["fullscreen", ["Control+Enter", "Meta+Enter", "Alt+Enter"]],
  ["large", ["Control+KeyB", "Meta+KeyB", "Alt+KeyE"]],
  ["panel", ["Control+KeyJ", "Meta+KeyJ", "Alt+KeyT"]],
  ["quickSave", ["Control+KeyS", "Meta+KeyS", "Alt+KeyS"]],
  ["quickLoad", ["Control+KeyO", "Meta+KeyO", "Alt+KeyL"]],
  ["reload", ["Control+KeyR", "Meta+KeyR", "Alt+KeyR"]],
];
const PARSED = BINDINGS.flatMap(([id, combos]) => combos.map((combo) => [id, parseKeybinding(combo)] as const));

/** The shortcut of a keyboard event, or `null`: used by `App.vue`. */
export function shortcutOf(event: KeyboardEvent): ShortcutId | null {
  return PARSED.find(([, presses]) => presses.length === 1 && matchKeybindingPress(event, presses[0] as KeybindingPress))?.[0] ?? null;
}
