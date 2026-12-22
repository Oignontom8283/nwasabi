// The watchpoints seen by the interface: those the core has set (it is the only source) and, for each, the
// recorded accesses, grouped by the instruction that makes them ("which instruction writes here?").

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";

export type WatchKind = "read" | "write" | "readwrite";

export interface Watchpoint {
  id: number;
  address: number;
  length: number;
  kind: WatchKind;
  stop: boolean;
}

/** The accesses of one instruction to one watchpoint. */
export interface HitRow {
  key: string;
  id: number;
  /** Address of the instruction that makes the access. */
  pc: number;
  write: boolean;
  /** Last address touched, its width and the last value read or written. */
  address: number;
  width: number;
  value: number;
  count: number;
}

const MAX_ROWS = 200;

export const watching = reactive({
  list: [] as Watchpoint[],
  rows: [] as HitRow[],
});

/** Reads the list of points set in the core again. */
export async function refreshWatches(emulator: Emulator): Promise<void> {
  const reply = await emulator.quiet({ cmd: "watch_list" });
  const list = reply.ok ? (reply.watches as Watchpoint[]) : [];
  if (JSON.stringify(list) !== JSON.stringify(watching.list)) watching.list = list;
  if (list.length === 0 && watching.rows.length > 0) watching.rows = [];
}

/** Collects the accesses observed since last time and adds them to the rows. */
export async function drainHits(emulator: Emulator): Promise<void> {
  const reply = await emulator.quiet({ cmd: "watch_hits" });
  if (!reply.ok) return;
  const hits = reply.hits as Array<{ id: number; address: number; width: number; write: boolean; value: number; pc: number }>;
  if (hits.length === 0) return;
  const byKey = new Map(watching.rows.map((row) => [row.key, row]));
  for (const hit of hits) {
    const key = `${hit.id}:${hit.pc}:${hit.write}`;
    const row = byKey.get(key);
    if (row) {
      row.count++;
      row.address = hit.address;
      row.width = hit.width;
      row.value = hit.value;
    } else {
      const created = { key, id: hit.id, pc: hit.pc, write: hit.write, address: hit.address, width: hit.width, value: hit.value, count: 1 };
      watching.rows.push(created);
      byKey.set(key, created);
    }
  }
  watching.rows.sort((a, b) => b.count - a.count);
  if (watching.rows.length > MAX_ROWS) watching.rows.length = MAX_ROWS;
}

/** Sets a watchpoint; returns the core's error message, or `null`. */
export async function addWatch(emulator: Emulator, address: number, length: number, kind: WatchKind, stop: boolean): Promise<string | null> {
  const reply = await emulator.quiet({ cmd: "watch", address, length, kind, stop });
  if (!reply.ok) return String(reply.error);
  await refreshWatches(emulator);
  return null;
}

export async function removeWatch(emulator: Emulator, id: number): Promise<void> {
  await emulator.quiet({ cmd: "unwatch", id });
  watching.rows = watching.rows.filter((row) => row.id !== id);
  await refreshWatches(emulator);
}

export const clearHits = (): void => void (watching.rows = []);
