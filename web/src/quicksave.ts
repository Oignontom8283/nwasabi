// Quick save of the emulation state in the browser (one slot), without going through a `.nds` file.
// Ctrl + S saves, Ctrl + O reloads. The state is that of `Player.dump`: application, memory, files, processor.

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";
import { idbGet, idbSet } from "./idb.js";
import { notify } from "./ui.js";

const KEY = "quick-state";
const META = "quick-state-meta";

export const quick = reactive<{ savedAt: number | null; appName: string }>({ savedAt: null, appName: "" });

/** Reads what is kept (date and application name), without loading the state itself. */
export async function refreshQuick(): Promise<void> {
  const meta = await idbGet<{ savedAt: number; appName: string }>(META);
  quick.savedAt = meta?.savedAt ?? null;
  quick.appName = meta?.appName ?? "";
}

/** Saves the state. The player refuses to save while running: we pause it for a moment, then resume. */
export async function quickSave(emulator: Emulator, messages: { saved: string; failed: string }): Promise<boolean> {
  const { state } = emulator;
  if (!state.loaded) return false;
  const wasRunning = state.running;
  if (wasRunning) await emulator.stop();
  const document = await emulator.dump(["app", "memory", "fs", "state"]);
  if (wasRunning) await emulator.start();
  const saved = !!document && (await idbSet(KEY, document));
  if (saved) {
    const meta = { savedAt: Date.now(), appName: state.appName };
    await idbSet(META, meta);
    quick.savedAt = meta.savedAt;
    quick.appName = meta.appName;
  }
  notify(saved ? messages.saved : messages.failed);
  return saved;
}

/** Reloads the saved state (the application it contains replaces the one that is running) then resumes the simulation. */
export async function quickLoad(emulator: Emulator, messages: { loaded: string; none: string; failed: string }): Promise<boolean> {
  const document = await idbGet<unknown>(KEY);
  if (!document) {
    notify(messages.none);
    return false;
  }
  const ok = (await emulator.restore(document)) === true;
  if (ok) await emulator.start();
  notify(ok ? messages.loaded : messages.failed);
  return ok;
}
