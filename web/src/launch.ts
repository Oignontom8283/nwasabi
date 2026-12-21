// What the page loads by itself at startup: `?nwa=`, `?data=`, `?flash=`, `?nmk=`, `?nfs=`, `?nds=`; `?model=` for the emulated model and `?firmware=` for the firmware layout.
// Addresses are relative to the page or absolute; another site must allow reading (CORS).
// Each value can also be the content itself: the bytes in base64 after `base64:`, or, for the JSON formats
// (`?nmk=`, `?nfs=`, `?flash=`, `?nds=`), the document written as is (it starts with `{`). `link:` in front of an
// address is accepted and changes nothing.
// In a JSON document, binary content can be a `"link:…"` link: it is followed before the document is given to the core.

import { fromBase64, toBase64 } from "@nwasabi/js";

export const FILE_PARAMS = ["nwa", "data", "flash", "nmk", "nfs", "nds"] as const;
export type FileParam = (typeof FILE_PARAMS)[number];

/** The addresses given in the page's URL (`null` if absent). */
export function launchParams(search = location.search): Record<FileParam, string | null> {
  const params = new URLSearchParams(search);
  return Object.fromEntries(FILE_PARAMS.map((name) => [name, params.get(name)])) as Record<FileParam, string | null>;
}

/** The model requested by `?model=` (`n0110`, `n0115` or `n0120`), if valid. */
export function launchModel(search = location.search): "n0110" | "n0115" | "n0120" | null {
  const value = new URLSearchParams(search).get("model")?.toLowerCase();
  return value === "n0110" || value === "n0115" || value === "n0120" ? value : null;
}

/** The firmware layout requested by `?firmware=` (`24` or `26.4.0`), if valid. */
export function launchFirmware(search = location.search): "24" | "26.4.0" | null {
  const value = new URLSearchParams(search).get("firmware");
  return value === "24" || value === "26.4.0" ? value : null;
}

/** True if the value is a JSON document written in the URL rather than an address: it starts with `{` (no address does). */
export function isInlineJson(value: string): boolean {
  return value.trimStart().startsWith("{");
}

/** The prefix of bytes written in base64 (`base64:f0VMRg…`). */
const BASE64 = "base64:";
/** The prefix of a link (`link:game.nwa`). */
const LINK = "link:";

/** True if the value carries its content (bytes in base64 or a JSON document) rather than an address. */
const isInline = (value: string): boolean => value.startsWith(BASE64) || isInlineJson(value);

/** The address of a value, without the `link:` prefix if present. */
const addressOf = (value: string): string => (value.startsWith(LINK) ? value.slice(LINK.length) : value);

/** The bytes written after `base64:`. The "URL" alphabet (`-`, `_`) is accepted, the final `=` is optional. An unencoded `+`
 * becomes a space when passed through the URL: base64 has no space, so each one is a `+` to restore. */
function inlineBytes(name: FileParam, value: string): Uint8Array {
  const text = value.slice(BASE64.length).replace(/ /g, "+").replace(/-/g, "+").replace(/_/g, "/");
  try {
    return fromBase64(text);
  } catch {
    throw new Base64Error(name);
  }
}

/** The text of a JSON parameter: the document written as is, its bytes in base64 (UTF-8), or the downloaded file. */
export async function launchText(name: FileParam, value: string): Promise<string> {
  if (isInlineJson(value)) return value;
  if (value.startsWith(BASE64)) return new TextDecoder().decode(inlineBytes(name, value));
  return (await fetchFile(addressOf(value))).text();
}

/** The bytes of a binary parameter: written in base64 after `base64:`, otherwise the file downloaded at this address. */
export async function launchBytes(name: FileParam, value: string): Promise<Uint8Array> {
  if (value.startsWith(BASE64)) return inlineBytes(name, value);
  return new Uint8Array(await (await fetchFile(addressOf(value))).arrayBuffer());
}

/** The name to cite in an error message: the address, or the parameter (`?nmk=`) for content written in the URL. */
export function sourceOf(name: FileParam, value: string): string {
  return isInline(value) ? `?${name}=` : addressOf(value);
}

/** The file name of a binary parameter: that of the address, or `fallback` for bytes written in the URL. */
export function bytesName(value: string, fallback: string): string {
  return isInline(value) ? fallback : fileNameOf(addressOf(value));
}

/** The address against which a document's links are resolved: that of the file, or the page for a document written in the URL. */
export function baseOf(value: string): string {
  return isInline(value) ? location.href : new URL(addressOf(value), location.href).href;
}

/** The address of a link: a text that starts with `link:`. */
function linkOf(value: unknown): string | null {
  return typeof value === "string" && value.startsWith(LINK) ? value.slice(LINK.length) : null;
}

/** Replaces each `"link:…"` link of the document with the downloaded bytes, in base64; relative addresses are
 * resolved against `base`. The downloads happen at the same time. */
export async function resolveLinks(document: unknown, base: string = location.href): Promise<unknown> {
  const url = linkOf(document);
  if (url !== null) {
    const reply = await fetchFile(new URL(url, base).href);
    return toBase64(new Uint8Array(await reply.arrayBuffer()));
  }
  if (Array.isArray(document)) return Promise.all(document.map((item) => resolveLinks(item, base)));
  if (typeof document === "object" && document !== null) {
    const entries = await Promise.all(Object.entries(document).map(async ([key, item]) => [key, await resolveLinks(item, base)]));
    return Object.fromEntries(entries);
  }
  return document;
}

/** Base64 bytes unreadable in the URL: `param` says which parameter. */
export class Base64Error extends Error {
  param: FileParam;
  constructor(param: FileParam) {
    super(`?${param}= : base64`);
    this.param = param;
  }
}

/** Download error: `url` says which address failed. */
export class FetchError extends Error {
  url: string;
  reason: string;
  constructor(url: string, reason: string) {
    super(`${url} : ${reason}`);
    this.url = url;
    this.reason = reason;
  }
}

/** Downloads a file. */
export async function fetchFile(url: string): Promise<Response> {
  let reply: Response;
  try {
    reply = await fetch(url, { mode: "cors" });
  } catch {
    throw new FetchError(url, "network");
  }
  if (!reply.ok) throw new FetchError(url, `http:${reply.status}`);
  return reply;
}

/** The file name of an address (`https://x.org/a/jeu.nwa?v=2` → `jeu.nwa`). */
export function fileNameOf(url: string): string {
  const path = new URL(url, location.href).pathname;
  return decodeURIComponent(path.slice(path.lastIndexOf("/") + 1)) || "application.nwa";
}
