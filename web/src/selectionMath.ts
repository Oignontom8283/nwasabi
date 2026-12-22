// The computations of a row selection (click, Shift + click, rectangle), with nothing else: testable alone.

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** Do the two boxes overlap (in width and height)? */
export const intersects = (a: Box, b: Box): boolean => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

/** Does the rectangle overlap at least one of the boxes? */
export const intersectsAny = (rect: Box, boxes: Box[]): boolean => boxes.some((b) => intersects(rect, b));

/** The smallest box that contains all the given boxes (`null` if there are none). */
export function union(boxes: Box[]): Box | null {
  if (!boxes.length) return null;
  const left = Math.min(...boxes.map((b) => b.x));
  const top = Math.min(...boxes.map((b) => b.y));
  const right = Math.max(...boxes.map((b) => b.x + b.w));
  const bottom = Math.max(...boxes.map((b) => b.y + b.h));
  return { x: left, y: top, w: right - left, h: bottom - top };
}

/** The rectangle drawn from `from` to `to` (in any direction). */
export const rectBetween = (from: { x: number; y: number }, to: { x: number; y: number }): Box => ({
  x: Math.min(from.x, to.x),
  y: Math.min(from.y, to.y),
  w: Math.abs(to.x - from.x),
  h: Math.abs(to.y - from.y),
});

/** The keys from `from` to `to` inclusive, in list order (empty if either is missing). */
export function rangeKeys<K>(keys: K[], from: K, to: K): K[] {
  const a = keys.indexOf(from);
  const b = keys.indexOf(to);
  if (a < 0 || b < 0) return [];
  return keys.slice(Math.min(a, b), Math.max(a, b) + 1);
}

/** The neighboring key of `current` (`delta` rows further), bounded to the list; the first if `current` is absent. */
export function neighbour<K>(keys: K[], current: K | null, delta: number): K | null {
  if (!keys.length) return null;
  const at = current === null ? -1 : keys.indexOf(current);
  if (at < 0) return keys[delta < 0 ? keys.length - 1 : 0] ?? null;
  return keys[Math.max(0, Math.min(keys.length - 1, at + delta))] ?? null;
}
