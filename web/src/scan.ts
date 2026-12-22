// Searching for values in memory, Cheat Engine style: a first search keeps the addresses whose
// value matches, then each following search (different value, "changed", "increased"...) removes those that no
// longer match, until only a few are left. This module touches neither the page nor the WebAssembly module: memory
// reading is given to it (`MemoryReader`), which lets it be tested alone.

/** The value types we can search for. */
export type ScanType = "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "f32" | "f64";

export const SCAN_TYPES: readonly ScanType[] = ["u8", "i8", "u16", "i16", "u32", "i32", "f32", "f64"];

/** Size in bytes of each type. */
export const SIZE: Record<ScanType, number> = { u8: 1, i8: 1, u16: 2, i16: 2, u32: 4, i32: 4, f32: 4, f64: 8 };

const isFloat = (type: ScanType): boolean => type === "f32" || type === "f64";

/** What is compared. `unknown` exists only for the first search: all addresses are kept. */
export type Compare = "exact" | "greater" | "less" | "between" | "changed" | "unchanged" | "increased" | "decreased" | "unknown";

/** The comparisons that need a typed value, one or two values. */
export const NEEDS_VALUE: ReadonlySet<Compare> = new Set(["exact", "greater", "less", "between"]);
/** The comparisons with the previous value, which only make sense from the second search on. */
export const NEEDS_PREVIOUS: ReadonlySet<Compare> = new Set(["changed", "unchanged", "increased", "decreased"]);

/** Reads the value of this type at `offset` (little-endian, like the processor). */
export function decode(view: DataView, offset: number, type: ScanType): number {
  switch (type) {
    case "u8":
      return view.getUint8(offset);
    case "i8":
      return view.getInt8(offset);
    case "u16":
      return view.getUint16(offset, true);
    case "i16":
      return view.getInt16(offset, true);
    case "u32":
      return view.getUint32(offset, true);
    case "i32":
      return view.getInt32(offset, true);
    case "f32":
      return view.getFloat32(offset, true);
    case "f64":
      return view.getFloat64(offset, true);
  }
}

/** The bytes of a value (the opposite of `decode`). */
export function encode(value: number, type: ScanType): Uint8Array {
  const bytes = new Uint8Array(SIZE[type]);
  const view = new DataView(bytes.buffer);
  switch (type) {
    case "u8":
      view.setUint8(0, value);
      break;
    case "i8":
      view.setInt8(0, value);
      break;
    case "u16":
      view.setUint16(0, value, true);
      break;
    case "i16":
      view.setInt16(0, value, true);
      break;
    case "u32":
      view.setUint32(0, value, true);
      break;
    case "i32":
      view.setInt32(0, value, true);
      break;
    case "f32":
      view.setFloat32(0, value, true);
      break;
    case "f64":
      view.setFloat64(0, value, true);
      break;
  }
  return bytes;
}

const RANGE: Record<Exclude<ScanType, "f32" | "f64">, [number, number]> = {
  u8: [0, 0xff],
  i8: [-0x80, 0x7f],
  u16: [0, 0xffff],
  i16: [-0x8000, 0x7fff],
  u32: [0, 0xffff_ffff],
  i32: [-0x8000_0000, 0x7fff_ffff],
};

/** Reads a typed value (decimal, or `0x…` for an integer). `null` if it is not valid for this type. */
export function parseValue(text: string, type: ScanType): number | null {
  const t = text.trim().replace(",", ".");
  if (t === "") return null;
  if (isFloat(type)) {
    const value = Number(t);
    return Number.isFinite(value) ? value : null;
  }
  const value = /^[-+]?0x[0-9a-f]+$/i.test(t) ? Number.parseInt(t, 16) : /^[-+]?\d+$/.test(t) ? Number.parseInt(t, 10) : Number.NaN;
  const [low, high] = RANGE[type as keyof typeof RANGE];
  return Number.isInteger(value) && value >= low && value <= high ? value : null;
}

/** The value written for display: floats are rounded to 7 significant digits. */
export function formatValue(value: number, type: ScanType): string {
  return isFloat(type) ? String(Number(value.toPrecision(type === "f32" ? 7 : 15))) : String(value);
}

/** Two floats are equal to within one millionth: a typed `0.1` finds the `0.1` of a 32-bit float. */
const near = (a: number, b: number): boolean => Math.abs(a - b) <= Math.max(1e-6, Math.abs(b) * 1e-6);

export interface Criteria {
  compare: Compare;
  type: ScanType;
  /** Typed value (`exact`, `greater`, `less`, start of `between`). */
  a?: number;
  /** End of `between`. */
  b?: number;
}

/** Does `value` match? `previous` is the value of the previous search (absent at the first one). */
export function matches(criteria: Criteria, value: number, previous?: number): boolean {
  if (Number.isNaN(value)) return false;
  const float = isFloat(criteria.type);
  const { a = 0, b = 0 } = criteria;
  switch (criteria.compare) {
    case "unknown":
      return true;
    case "exact":
      return float ? near(value, a) : value === a;
    case "greater":
      return value > a;
    case "less":
      return value < a;
    case "between":
      return value >= Math.min(a, b) && value <= Math.max(a, b);
    case "changed":
      return previous !== undefined && (float ? !near(value, previous) : value !== previous);
    case "unchanged":
      return previous !== undefined && (float ? near(value, previous) : value === previous);
    case "increased":
      return previous !== undefined && value > previous && !(float && near(value, previous));
    case "decreased":
      return previous !== undefined && value < previous && !(float && near(value, previous));
  }
}

/** A memory area to scan. */
export interface ScanRegion {
  base: number;
  size: number;
}

/** Reads `length` bytes at `address`; `null` if the read fails. */
export type MemoryReader = (address: number, length: number) => Promise<Uint8Array | null>;

/** Bytes read at once: one read per chunk, not one per address. */
const CHUNK = 1 << 16;

/** The matching addresses, with their current value and the one from the previous search. */
export class Scan {
  addresses: number[] = [];
  values: number[] = [];
  previous: number[] = [];
  type: ScanType = "u32";
  /** More cells than we want to keep: the search stopped. */
  truncated = false;

  constructor(private readonly limit = 4_000_000) {}

  get count(): number {
    return this.addresses.length;
  }

  /** First search, in these areas. `aligned`: only at addresses that are multiples of the type's size. */
  async first(regions: readonly ScanRegion[], read: MemoryReader, criteria: Criteria, aligned = true): Promise<void> {
    this.addresses = [];
    this.values = [];
    this.previous = [];
    this.type = criteria.type;
    this.truncated = false;
    const size = SIZE[criteria.type];
    const step = aligned ? size : 1;
    for (const region of regions) {
      for (let start = 0; start < region.size; start += CHUNK) {
        const length = Math.min(CHUNK + size - 1, region.size - start);
        const bytes = await read(region.base + start, length);
        if (!bytes) continue;
        const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
        const first = aligned ? (step - ((region.base + start) % step)) % step : 0;
        for (let offset = first; offset < Math.min(CHUNK, length) && offset + size <= bytes.length; offset += step) {
          const value = decode(view, offset, criteria.type);
          if (!matches(criteria, value)) continue;
          if (this.addresses.length >= this.limit) {
            this.truncated = true;
            return;
          }
          this.addresses.push(region.base + start + offset);
          this.values.push(value);
        }
      }
    }
  }

  /** Next search: reads the kept addresses again and keeps only those whose new value matches. */
  async next(read: MemoryReader, criteria: Criteria): Promise<void> {
    const size = SIZE[this.type];
    const addresses: number[] = [];
    const values: number[] = [];
    const previous: number[] = [];
    let chunkStart = -1;
    let view: DataView | null = null;
    let length = 0;
    for (let i = 0; i < this.addresses.length; i++) {
      const address = this.addresses[i] as number;
      if (view === null || address < chunkStart || address + size > chunkStart + length) {
        chunkStart = address;
        const wanted = Math.min(CHUNK, (this.addresses[this.addresses.length - 1] as number) + size - address);
        const bytes = await read(address, wanted);
        view = bytes ? new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength) : null;
        length = bytes?.length ?? 0;
        if (!view) continue;
      }
      if (address + size > chunkStart + length) continue;
      const value = decode(view, address - chunkStart, this.type);
      const before = this.values[i] as number;
      if (!matches({ ...criteria, type: this.type }, value, before)) continue;
      addresses.push(address);
      values.push(value);
      previous.push(before);
    }
    this.addresses = addresses;
    this.values = values;
    this.previous = previous;
  }
}

// ---- typed values to be written to memory ------------------------------------------------------

/** How a number is typed: in decimal, or in hexadecimal (the raw bytes, for a float too). */
export type Base = "dec" | "hex";

/**
 * The bytes to write to memory for the typed value, in the order they are written (`bigEndian`: most significant byte
 * first). `null` if the input is not valid for this type: out of range, or more digits than bytes.
 */
export function valueBytes(type: ScanType, base: Base, text: string, bigEndian = false): Uint8Array | null {
  const size = SIZE[type];
  let little: Uint8Array;
  if (base === "dec") {
    const value = parseValue(text, type);
    if (value === null) return null;
    little = encode(value, type);
  } else {
    const digits = text.trim().replace(/^0x/i, "").replace(/[\s_]/g, "");
    if (!/^[0-9a-f]+$/i.test(digits) || digits.length > size * 2) return null;
    const padded = digits.padStart(size * 2, "0");
    // The text is written most significant first; the processor's memory stores the least significant first.
    little = Uint8Array.from({ length: size }, (_, i) => Number.parseInt(padded.slice(padded.length - 2 * (i + 1), padded.length - 2 * i), 16));
  }
  return bigEndian ? little.reverse() : little;
}

/** `pattern` repeated (and cut) to cover exactly `length` bytes. */
export function tile(pattern: Uint8Array, length: number): Uint8Array {
  const out = new Uint8Array(length);
  for (let i = 0; i < length; i++) out[i] = pattern[i % pattern.length] as number;
  return out;
}
