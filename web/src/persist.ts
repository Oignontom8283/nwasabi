// Keeping the calculator's files in the browser (optional setting, off by default): on each
// change they are copied (in `.nfs` format) into the site's storage, and put back into each new device.
// They are shared by everything running on this site, in this browser; the user can erase everything.
// Turning it on also asks the browser to make the storage "persistent" (it no longer clears it by itself).

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";
import { clearRecent } from "./recent.js";
import { remember } from "./util.js";
import { poll } from "./poll.js";

/** A `.nfs` document: only what this module reads is described. */
interface Nfs {
  files?: unknown[];
}

const KEY = "nwasabi.files";
const ENABLED = "nwasabi.keepFiles";
const POLL_MS = 1000;

export const keep = reactive({
  enabled: remember.get<boolean | null>(ENABLED, null) === true,
  /** Did the browser grant persistent storage? `null`: not requested or not supported. */
  persistent: null as boolean | null,
  /** What is kept: number of files and size of the storage used, or `null`. */
  stored: summary(remember.get<Nfs | null>(KEY, null)),
  /** Did the last save fail (storage full or blocked)? */
  failed: false,
});

function summary(doc: Nfs | null): { files: number; bytes: number } | null {
  if (!doc?.files) return null;
  return { files: doc.files.length, bytes: JSON.stringify(doc).length };
}

let emulator: Emulator | null = null;
let lastGeneration = -1;
let lastDevice = -1;
let stopPolling: () => void = () => {};

/** Gives the emulator the files to put back into each new device (it does it itself, before the first frame). */
function offerKept(): void {
  emulator?.setKept(keep.enabled ? remember.get<Nfs | null>(KEY, null) : null);
}

async function save() {
  if (!keep.enabled || !emulator?.state.ready) return;
  // The files' "generation" starts again from zero in each new device: it is compared only within the same device.
  const device = emulator.state.deviceSeq;
  const list = await emulator.quiet({ cmd: "fs_list" });
  if (!list.ok || (list.generation === lastGeneration && device === lastDevice)) return;
  const reply = await emulator.quiet({ cmd: "fs_export" });
  // The setting may have changed during these exchanges: we do not write what we have just forbidden or erased.
  if (!reply.ok || !keep.enabled) return;
  const stored = remember.set(KEY, reply.nfs);
  keep.failed = !stored;
  keep.stored = summary(reply.nfs);
  // A failed save (storage full) will be retried at the next poll.
  if (stored) {
    lastGeneration = list.generation;
    lastDevice = device;
  }
}

/** Plugs the persistence into the emulator: to call once. */
export function attachPersistence(target: Emulator): void {
  emulator = target;
  offerKept();
  // A change made in the Files tab is copied right away, without waiting for the next poll: reloading the page just
  // after must lose nothing.
  target.onFilesChanged(() => void save());
  stopPolling();
  stopPolling = poll(save, POLL_MS);
}

/** The visitor has not answered yet: the site asks the question on the first visit. */
export const needsAnswer = (): boolean => remember.get<boolean | null>(ENABLED, null) === null;

export async function enableKeeping() {
  try {
    keep.persistent = (await navigator.storage?.persist?.()) ?? null;
  } catch {
    keep.persistent = null;
  }
  keep.enabled = true;
  remember.set(ENABLED, true);
  lastGeneration = -1;
  offerKept();
  await save();
}

export function disableKeeping() {
  keep.enabled = false;
  remember.set(ENABLED, false);
  offerKept();
}

/** Erases the kept files (not those of the current device). */
export async function clearKept() {
  remember.remove(KEY);
  void clearRecent();
  keep.stored = null;
  offerKept();
  // What is in the current device is not copied again right away: only a change will do it.
  lastGeneration = (await emulator?.quiet({ cmd: "fs_list" }))?.generation ?? -1;
  lastDevice = emulator?.state.deviceSeq ?? -1;
}

export async function checkPersistent() {
  try {
    keep.persistent = (await navigator.storage?.persisted?.()) ?? null;
  } catch {
    keep.persistent = null;
  }
}
