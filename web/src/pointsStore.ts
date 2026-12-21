// Breakpoints and watchpoints seen together. The core only knows the active points; those that are disabled are removed
// from the core and kept here, to be set again on reactivation.

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";

export interface Condition {
  register: string;
  op: string;
  value: number;
}
export interface BreakPoint {
  address: number;
  condition?: Condition;
}
export interface WatchPoint {
  id: number;
  address: number;
  length: number;
  kind: string;
  stop: boolean;
}
export type DisabledPoint = { kind: "break"; point: BreakPoint } | { kind: "watch"; point: Omit<WatchPoint, "id"> };

export const points = reactive({
  breaks: [] as BreakPoint[],
  watches: [] as WatchPoint[],
  disabled: [] as DisabledPoint[],
  /** Address to offer in the Points view's form (requested from the code). */
  pending: null as number | null,
});

export async function refreshPoints(emulator: Emulator): Promise<void> {
  const b = await emulator.quiet({ cmd: "breaks" });
  const w = await emulator.quiet({ cmd: "watch_list" });
  const breaks = b.ok ? (b.details as BreakPoint[]) : [];
  const watches = w.ok ? (w.watches as WatchPoint[]) : [];
  if (JSON.stringify(breaks) !== JSON.stringify(points.breaks)) points.breaks = breaks;
  if (JSON.stringify(watches) !== JSON.stringify(points.watches)) points.watches = watches;
}

/** Sets a breakpoint (with its optional condition); returns the core's error message, or `null`. */
export async function addBreak(emulator: Emulator, address: number, condition?: Condition): Promise<string | null> {
  const reply = await emulator.quiet({ cmd: "break", address, condition: condition ?? null });
  if (!reply.ok) return String(reply.error);
  await refreshPoints(emulator);
  return null;
}

export async function removeBreak(emulator: Emulator, address: number): Promise<void> {
  await emulator.quiet({ cmd: "unbreak", address });
  await refreshPoints(emulator);
}

export async function removeWatchPoint(emulator: Emulator, id: number): Promise<void> {
  await emulator.quiet({ cmd: "unwatch", id });
  await refreshPoints(emulator);
}

/** Changes what happens on access: stop the application or only record it (the core sets the point again). */
export async function setStop(emulator: Emulator, w: WatchPoint, stop: boolean): Promise<void> {
  await emulator.quiet({ cmd: "unwatch", id: w.id });
  await emulator.quiet({ cmd: "watch", address: w.address, length: w.length, kind: w.kind, stop });
  await refreshPoints(emulator);
}

/** Disables an active point: it leaves the core but stays in the list. */
export async function disable(emulator: Emulator, entry: DisabledPoint): Promise<void> {
  if (entry.kind === "break") await emulator.quiet({ cmd: "unbreak", address: entry.point.address });
  else {
    const found = points.watches.find((w) => w.address === entry.point.address && w.length === entry.point.length && w.kind === entry.point.kind);
    if (found) await emulator.quiet({ cmd: "unwatch", id: found.id });
  }
  points.disabled.push(entry);
  await refreshPoints(emulator);
}

/** Enables a disabled point again (sets it again in the core). */
export async function enable(emulator: Emulator, index: number): Promise<void> {
  const [entry] = points.disabled.splice(index, 1);
  if (!entry) return;
  if (entry.kind === "break") await addBreak(emulator, entry.point.address, entry.point.condition);
  else await emulator.quiet({ cmd: "watch", address: entry.point.address, length: entry.point.length, kind: entry.point.kind, stop: entry.point.stop });
  await refreshPoints(emulator);
}

/** Empties the list of disabled points (new application, for example). */
export const forgetDisabled = (): void => void (points.disabled = []);

/** `reg op value`: the condition of a `break … if …`, or an error. */
export function parseCondition(text: string): Condition | null {
  const m = /^\s*\$?(r\d{1,2}|sp|lr|pc)\s*(==|!=|<=|>=|<|>|&)\s*(0x[0-9a-f]+|\d+)\s*$/i.exec(text);
  return m ? { register: (m[1] as string).toLowerCase(), op: m[2] as string, value: Number(m[3]) } : null;
}

export const describeCondition = (c: Condition): string => `${c.register} ${c.op} ${c.value}`;
