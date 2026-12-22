// The last applications opened, kept in the browser (IndexedDB) with the same permission as the calculator's files:
// they are offered in the menu to reopen them without going back to find the file.

import { reactive } from "vue";
import { idbDelete, idbGet, idbSet } from "./idb.js";

const KEY = "recent-apps";
const MAX = 6;

interface Stored {
  name: string;
  bytes: Uint8Array;
  at: number;
}

/** What the menu shows: the name and the opening date. */
export const recent = reactive({ items: [] as Array<{ name: string; at: number }> });

const summary = (list: Stored[]) => list.map(({ name, at }) => ({ name, at }));

/** Reads the kept list again (at startup). */
export async function refreshRecent(): Promise<void> {
  recent.items = summary((await idbGet<Stored[]>(KEY)) ?? []);
}

/** Remembers an opened application (most recent first; the same name appears only once). */
export async function rememberApp(name: string, bytes: Uint8Array): Promise<void> {
  const list = ((await idbGet<Stored[]>(KEY)) ?? []).filter((item) => item.name !== name);
  list.unshift({ name, bytes, at: Date.now() });
  list.length = Math.min(list.length, MAX);
  if (await idbSet(KEY, list)) recent.items = summary(list);
}

/** The content of a recent application, or `null`. */
export async function recentBytes(name: string): Promise<Uint8Array | null> {
  return ((await idbGet<Stored[]>(KEY)) ?? []).find((item) => item.name === name)?.bytes ?? null;
}

export async function clearRecent(): Promise<void> {
  await idbDelete(KEY);
  recent.items = [];
}
