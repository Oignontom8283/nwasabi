// Memory bookmarks: named areas, remembered per application (by its name) in the browser.

import { reactive } from "vue";
import type { ScanType } from "./scan.js";
import { hex0x, remember } from "./util.js";

export interface Bookmark {
  id: number;
  name: string;
  address: number;
  length: number;
  /** How to read and write the area's value (the start of the area, if it is longer). */
  type?: ScanType;
}

/** The default type of an area: the one that fits its length (1, 2 or 4 bytes). */
export const defaultType = (length: number): ScanType => (length >= 4 ? "u32" : length >= 2 ? "u16" : "u8");
/** The type of a bookmark, whether chosen or not. */
export const typeOf = (b: Bookmark): ScanType => b.type ?? defaultType(b.length);

const PREFIX = "nwasabi.bookmarks.";

export const bookmarks = reactive({ app: "", list: [] as Bookmark[] });

/** Loads this application's bookmarks. */
export function loadBookmarks(app: string): void {
  bookmarks.app = app;
  bookmarks.list = app ? remember.get<Bookmark[]>(PREFIX + app, []) : [];
}

function save(): void {
  if (!bookmarks.app) return;
  if (bookmarks.list.length === 0) remember.remove(PREFIX + bookmarks.app);
  else remember.set(PREFIX + bookmarks.app, bookmarks.list);
}

/** Adds a bookmark (the default name is the address). Returns `false` if there is no application. */
export function addBookmark(address: number, length: number, name = ""): boolean {
  if (!bookmarks.app) return false;
  const id = bookmarks.list.reduce((max, b) => Math.max(max, b.id), 0) + 1;
  bookmarks.list.push({ id, name: name || hex0x(address), address, length });
  save();
  return true;
}

export function renameBookmark(id: number, name: string): void {
  const found = bookmarks.list.find((b) => b.id === id);
  if (found) found.name = name;
  save();
}

export function setBookmarkType(id: number, type: ScanType): void {
  const found = bookmarks.list.find((b) => b.id === id);
  if (found) found.type = type;
  save();
}

export function removeBookmark(id: number): void {
  bookmarks.list = bookmarks.list.filter((b) => b.id !== id);
  save();
}
