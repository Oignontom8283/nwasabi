// Row selection like in a file explorer: click, Ctrl + click (add or remove), Shift + click (range), arrows (with
// Shift to extend), Ctrl + A, click on empty space (deselect) and rectangle drawn in free space. The rectangle starts only on
// empty space (the free bar of a row or the list background): pressing on text keeps the browser's text selection, and
// during a rectangle the browser selects and drags nothing. A row is picked when the rectangle touches one of its
// texts (or one of its icons), not when it merely crosses its width.

import { ref } from "vue";
import type { Ref } from "vue";
import { intersectsAny, neighbour, rangeKeys, rectBetween } from "../selectionMath.js";
import type { Box } from "../selectionMath.js";

export interface RowSelectionOptions<K extends string | number> {
  /** The area that contains the rows (it scrolls, and the rectangle is drawn inside it). */
  container: Ref<HTMLElement | null>;
  /** The row keys, in displayed order. */
  keys: () => K[];
  /** `data-…` attribute that carries the key on each row (e.g. `data-addr`). */
  attribute: string;
  /** Reads the key back from the attribute's value. */
  parse: (raw: string) => K;
}

/** Beyond this distance (pixels), a press on empty space becomes a rectangle; below it, it is a click. */
const THRESHOLD = 4;

export function useRowSelection<K extends string | number>(options: RowSelectionOptions<K>) {
  const selected = ref(new Set<K>()) as Ref<Set<K>>;
  const band = ref<Box | null>(null);
  /** The starting row of ranges (Shift + click) and the "active" row of the arrows. */
  let anchor: K | null = null;
  const caret = ref<K | null>(null) as Ref<K | null>;
  let start: { x: number; y: number; id: number } | null = null;
  let base = new Set<K>();
  let moved = false;
  /** The press happened on the list background (not on a row). */
  let onBackground = false;

  const set = (keys: Iterable<K>) => (selected.value = new Set(keys));
  const clear = () => set([]);
  const selectAll = () => set(options.keys());
  const only = (key: K) => {
    set([key]);
    anchor = caret.value = key;
  };

  /** A click on a row, with its modifier keys. */
  function click(key: K, event: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) {
    if (event.ctrlKey || event.metaKey) {
      const next = new Set(selected.value);
      if (!next.delete(key)) next.add(key);
      selected.value = next;
      anchor = key;
    } else if (event.shiftKey && anchor !== null) set(rangeKeys(options.keys(), anchor, key));
    else only(key);
    caret.value = key;
  }

  /** Up or down arrow: moves the active row; with `extend`, extends the selection from the starting point. Returns the new row. */
  function move(delta: number, extend: boolean): K | null {
    const next = neighbour(options.keys(), caret.value, delta);
    if (next === null) return null;
    if (extend && anchor !== null) set(rangeKeys(options.keys(), anchor, next));
    else only(next);
    caret.value = next;
    return next;
  }

  const fromRect = (r: DOMRect, area: HTMLElement): Box => {
    const origin = area.getBoundingClientRect();
    return { x: r.left - origin.left + area.scrollLeft, y: r.top - origin.top + area.scrollTop, w: r.width, h: r.height };
  };

  /**
   * The boxes of a row's content: those of its texts, as close to the letters as possible (not the column width), and those
   * of its elements without text (an icon). Elements marked `data-empty` (a bar that fills the row) do not count.
   */
  function contentBoxes(row: HTMLElement, area: HTMLElement): Box[] {
    const boxes: Box[] = [];
    for (const child of row.children) {
      if (!(child instanceof HTMLElement) || child.hasAttribute("data-empty") || child.offsetWidth === 0) continue;
      if (child.textContent?.trim()) {
        const range = document.createRange();
        range.selectNodeContents(child);
        for (const r of range.getClientRects()) if (r.width > 0 && r.height > 0) boxes.push(fromRect(r, area));
      } else boxes.push(fromRect(child.getBoundingClientRect(), area));
    }
    return boxes.length ? boxes : [fromRect(row.getBoundingClientRect(), area)];
  }

  const emptySpace = (target: EventTarget | null, area: HTMLElement) =>
    target === area || (target instanceof HTMLElement && (target.hasAttribute(options.attribute) || target.hasAttribute("data-empty")) && area.contains(target));

  function pointerDown(event: PointerEvent) {
    const area = options.container.value;
    if (!area || event.button !== 0 || !emptySpace(event.target, area)) return;
    // A selection rectangle is not a text selection: the browser must not start its own (nor drag it).
    event.preventDefault();
    getSelection()?.removeAllRanges();
    area.focus({ preventScroll: true });
    area.style.userSelect = "none";
    // The release may happen outside the list: we follow it on the window so the text selection is always given back.
    window.addEventListener("pointerup", pointerUp);
    window.addEventListener("pointercancel", pointerUp);
    onBackground = event.target === area;
    const origin = area.getBoundingClientRect();
    start = { x: event.clientX - origin.left + area.scrollLeft, y: event.clientY - origin.top + area.scrollTop, id: event.pointerId };
    base = event.ctrlKey || event.metaKey || event.shiftKey ? new Set(selected.value) : new Set();
    moved = false;
  }

  function pointerMove(event: PointerEvent) {
    const area = options.container.value;
    if (!area || !start) return;
    const origin = area.getBoundingClientRect();
    const point = { x: event.clientX - origin.left + area.scrollLeft, y: event.clientY - origin.top + area.scrollTop };
    if (!moved) {
      if (Math.hypot(point.x - start.x, point.y - start.y) < THRESHOLD) return;
      moved = true;
      area.setPointerCapture(start.id);
      if (!base.size) clear();
    }
    const rect = rectBetween(start, point);
    band.value = rect;
    const next = new Set(base);
    for (const row of area.querySelectorAll<HTMLElement>(`[${options.attribute}]`)) {
      if (intersectsAny(rect, contentBoxes(row, area))) next.add(options.parse(row.getAttribute(options.attribute) ?? ""));
    }
    selected.value = next;
  }

  function pointerUp() {
    window.removeEventListener("pointerup", pointerUp);
    window.removeEventListener("pointercancel", pointerUp);
    const area = options.container.value;
    if (area) area.style.userSelect = "";
    // Like in a file explorer: a click on empty space, with no rectangle or key, deselects everything.
    if (start && !moved && onBackground && !base.size) clear();
    start = null;
    band.value = null;
  }

  /** The browser wants to drag the selected text: a row is dropped nowhere, so we prevent it. */
  const dragStart = (event: Event) => event.preventDefault();

  /** After a rectangle, the following "click" must not trigger a simple selection: to test in the click handler. */
  const wasDrag = () => {
    const drag = moved;
    moved = false;
    return drag;
  };

  return { selected, band, caret, set, clear, selectAll, only, click, move, wasDrag, pointerDown, pointerMove, pointerUp, dragStart };
}
