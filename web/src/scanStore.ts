// The state of the value search, outside the components: it is found again when returning to the Memory tab, and the three
// parts of the interface (settings, results, list) share it without redrawing each other.

import { reactive, ref, shallowRef } from "vue";
import type { Emulator } from "./emulator.js";
import { Scan, SIZE, decode, encode } from "./scan.js";
import type { MemoryReader, ScanType } from "./scan.js";
import { hex, hexToBytes } from "./util.js";

export interface Watched {
  id: number;
  description: string;
  address: number;
  type: ScanType;
  /** Value read at the last poll, or `null` if the read failed. */
  current: number | null;
  /** Value held permanently ("hold"), or `null`. */
  frozen: number | null;
  /** Text being typed in the value field, or `null`: while typing, polls do not replace it. */
  draft: string | null;
}

export const scan = shallowRef(new Scan());
export const store = reactive({
  started: false,
  busy: false,
  /** Increases with each search: the results are recomputed. */
  revision: 0,
  watched: [] as Watched[],
  nextId: 1,
});
/** The list's errors (typed value refused, write impossible). */
export const listMessage = ref("");

/** Reading and writing the emulator's memory, for the search and the list. */
export function memoryAccess(emulator: Emulator) {
  const read: MemoryReader = async (address, length) => {
    const reply = await emulator.quiet({ cmd: "memory_read", address, length });
    return reply.ok ? hexToBytes(String(reply.hex)) : null;
  };

  async function readValue(address: number, type: ScanType): Promise<number | null> {
    const bytes = await read(address, SIZE[type]);
    return bytes && bytes.length === SIZE[type] ? decode(new DataView(bytes.buffer, bytes.byteOffset), 0, type) : null;
  }

  async function writeValue(address: number, type: ScanType, value: number): Promise<boolean> {
    const hexText = Array.from(encode(value, type), (b) => hex(b, 2)).join("");
    return (await emulator.quiet({ cmd: "memory_write", address, hex: hexText })).ok;
  }

  return { read, readValue, writeValue };
}

export function addWatched(address: number, type: ScanType, value: number | null): void {
  if (store.watched.some((w) => w.address === address && w.type === type)) return;
  store.watched.push({ id: store.nextId++, description: "", address, type, current: value, frozen: null, draft: null });
}
