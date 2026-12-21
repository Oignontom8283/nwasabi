// Memory snapshots: we photograph the writable areas (RAM), then compare with the current state to see
// what changed, by byte range.

export interface Snapshot {
  takenAt: number;
  /** One copy per area: start address and bytes. */
  parts: Array<{ base: number; bytes: Uint8Array }>;
}

export interface Change {
  address: number;
  length: number;
  before: Uint8Array;
  after: Uint8Array;
}

/** The byte ranges that differ between two copies of the same area. Differences less than `gap` bytes apart form one range. */
export function diffBytes(base: number, before: Uint8Array, after: Uint8Array, gap = 4): Change[] {
  const changes: Change[] = [];
  const length = Math.min(before.length, after.length);
  let start = -1;
  let last = -1;
  const close = () => {
    if (start < 0) return;
    changes.push({ address: base + start, length: last - start + 1, before: before.slice(start, last + 1), after: after.slice(start, last + 1) });
    start = -1;
  };
  for (let i = 0; i < length; i++) {
    if (before[i] === after[i]) continue;
    if (start >= 0 && i - last > gap) close();
    if (start < 0) start = i;
    last = i;
  }
  close();
  return changes;
}

/** All the differences between a snapshot and the current state (same areas, same order). */
export function compare(snapshot: Snapshot, now: Array<{ base: number; bytes: Uint8Array }>): Change[] {
  return snapshot.parts.flatMap((part, i) => (now[i] ? diffBytes(part.base, part.bytes, now[i].bytes) : []));
}
