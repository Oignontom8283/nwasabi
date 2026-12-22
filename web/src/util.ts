// Small functions shared by the views.

export const hex = (n: number, width = 8) => (n >>> 0).toString(16).padStart(width, "0");
export const hex0x = (n: number, width = 8) => `0x${hex(n, width)}`;

/** Unit symbols by language (French writes `o` for octet). */
const BYTE_UNITS: Record<string, string[]> = { fr: ["o", "Kio", "Mio", "Gio"], en: ["B", "KiB", "MiB", "GiB"] };

/** Readable size: 1536 → "1,5 Kio" (French), "1.5 KiB" (English). */
export function formatBytes(n: number, locale: string): string {
  const units = BYTE_UNITS[locale.split("-")[0] ?? ""] ?? (BYTE_UNITS.en as string[]);
  let value = n;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const text = new Intl.NumberFormat(locale, { maximumFractionDigits: unit ? 1 : 0 }).format(value);
  return `${text} ${units[unit]}`;
}

/** Readable duration from milliseconds: 3723000 → "1:02:03". */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const two = (n: number) => String(n).padStart(2, "0");
  return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/** Reads a typed address: `0x20000000`, `20000000h`, or decimal. `undefined` if invalid. */
export function parseAddress(text: string): number | undefined {
  const t = String(text).trim().replace(/_/g, "");
  if (!t) return undefined;
  let n: number;
  if (/^0x[0-9a-f]+$/i.test(t)) n = parseInt(t.slice(2), 16);
  else if (/^[0-9a-f]+h$/i.test(t)) n = parseInt(t.slice(0, -1), 16);
  else if (/^\d+$/.test(t)) n = parseInt(t, 10);
  else return undefined;
  return Number.isFinite(n) && n >= 0 && n <= 0xffffffff ? n >>> 0 : undefined;
}

/** Downloads content under this name. */
export function download(name: string, content: BlobPart, type = "application/octet-stream"): void {
  const blob = content instanceof Blob ? content : new Blob([content], { type });
  const url = URL.createObjectURL(blob);
  const link = Object.assign(document.createElement("a"), { href: url, download: name });
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** Reads a file chosen by the user. */
export const readBytes = async (file: Blob) => new Uint8Array(await file.arrayBuffer());

/** The same name without its extension. */
export const stem = (name: string) => String(name).replace(/\.[^.]+$/, "");

/** Browser storage that never throws (private browsing, blocked storage...). */
export const remember = {
  get<T>(key: string, fallback: T): T {
    try {
      const value = localStorage.getItem(key);
      return value === null ? fallback : JSON.parse(value);
    } catch {
      return fallback;
    }
  },
  set(key: string, value: unknown): boolean {
    try {
      localStorage.setItem(key, JSON.stringify(value));
      return true;
    } catch {
      return false; // storage full or blocked
    }
  },
  remove(key: string): void {
    try {
      localStorage.removeItem(key);
    } catch {
      /* nothing to do */
    }
  },
};

/** The value of the field (`input`, `select`, `textarea`) that emitted the event. */
export const valueOf = (event: Event): string => (event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement).value;

/** The checked state of the checkbox that emitted the event. */
export const checkedOf = (event: Event): boolean => (event.target as HTMLInputElement).checked;

/**
 * Replaces the value of a ref only if it changed (comparing the data, not the objects): a periodic poll that returns the same
 * data must not redraw the view, or open menus and hover states would be lost.
 */
export function assignIfChanged<T>(target: { value: T }, value: T): void {
  if (JSON.stringify(target.value) !== JSON.stringify(value)) target.value = value;
}

/** The bytes of a hexadecimal text (`"deadbeef"`), as the module returns them for a memory read. */
export function hexToBytes(text: string): Uint8Array {
  const bytes = new Uint8Array(text.length >> 1);
  const digit = (code: number) => (code <= 57 ? code - 48 : (code | 32) - 87);
  for (let i = 0; i < bytes.length; i++) bytes[i] = (digit(text.charCodeAt(2 * i)) << 4) | digit(text.charCodeAt(2 * i + 1));
  return bytes;
}
