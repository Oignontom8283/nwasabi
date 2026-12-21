// Wrapper around the nwasabi WebAssembly module (no dependencies).
//
// The module only speaks through pointers: we write a JSON request into its memory, call
// `nwasabi_request`, then read the reply back. Requests and replies are those of the session
// protocol (see the `help` command), the same as those of `nwasabi-cli session`.

export const SCREEN_WIDTH = 320;
export const SCREEN_HEIGHT = 240;

/** A protocol request: `cmd` plus the fields specific to the command. */
export interface Request {
  cmd: string;
  [field: string]: unknown;
}

/** A protocol reply: `ok`, then `error` or the fields specific to the command. */
export interface Reply {
  ok: boolean;
  error?: string;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  [field: string]: any;
}

/** An HTTP response (what `fetch` returns), seen from the angle we need: this package does not assume a browser. */
export interface ResponseLike {
  clone(): ResponseLike;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/** What `Nwasabi.load` accepts: an HTTP response, bytes (for example `fs.readFileSync`) or an already compiled module. */
export type WasmSource = ResponseLike | ArrayBuffer | Uint8Array | WebAssembly.Module;

/** An RGBA image to fill: a browser `ImageData`, or any object that has a `data` buffer. */
export interface RgbaTarget {
  data: Uint8ClampedArray;
}

/** The functions exported by the module (see `src/wasm.rs` in the nwasabi repository). */
interface Exports {
  memory: WebAssembly.Memory;
  nwasabi_alloc(length: number): number;
  nwasabi_free(pointer: number, length: number): void;
  nwasabi_request(pointer: number, length: number): number;
  nwasabi_response_ptr(): number;
  nwasabi_framebuffer_ptr(): number;
  nwasabi_framebuffer_len(): number;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Bytes to base64 (in chunks: `String.fromCharCode` does not support very long arrays). */
export function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) {
    text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(text);
}

/** base64 to bytes. */
export function fromBase64(text: string): Uint8Array {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function isResponse(source: WasmSource): source is ResponseLike {
  return (
    typeof source === "object" &&
    typeof (source as ResponseLike).clone === "function" &&
    typeof (source as ResponseLike).arrayBuffer === "function" &&
    typeof WebAssembly.instantiateStreaming === "function"
  );
}

export class Nwasabi {
  private readonly wasm: Exports;

  private constructor(exports: WebAssembly.Exports) {
    this.wasm = exports as unknown as Exports;
  }

  /**
   * Loads the module. The caller must provide the `.wasm` (this package does not ship one):
   * a `Response` (`fetch`), bytes or a `WebAssembly.Module`.
   */
  static async load(source: WasmSource): Promise<Nwasabi> {
    let instance: WebAssembly.Instance;
    if (source instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(source, {});
    } else if (isResponse(source)) {
      // Streaming compilation requires the `application/wasm` MIME type, which some servers
      // (old `python -m http.server`...) do not send: in that case we reload the bytes.
      const copy = source.clone();
      try {
        instance = (
          await WebAssembly.instantiateStreaming(source as unknown as Response, {})
        ).instance;
      } catch (error) {
        if (!(error instanceof TypeError)) throw error;
        instance = (await WebAssembly.instantiate(await copy.arrayBuffer(), {})).instance;
      }
    } else {
      instance = (await WebAssembly.instantiate(source as BufferSource, {})).instance;
    }
    return new Nwasabi(instance.exports);
  }

  /**
   * Sends a request and returns the reply. An `{ok: false}` reply is not an exception: it is up
   * to you to check `ok`. A module failure (trap) does throw an exception.
   */
  request(request: Request): Reply {
    const bytes = encoder.encode(JSON.stringify(request));
    const pointer = this.wasm.nwasabi_alloc(bytes.length);
    new Uint8Array(this.wasm.memory.buffer, pointer, bytes.length).set(bytes);
    const length = this.wasm.nwasabi_request(pointer, bytes.length);
    this.wasm.nwasabi_free(pointer, bytes.length);
    const reply = new Uint8Array(this.wasm.memory.buffer, this.wasm.nwasabi_response_ptr(), length);
    return JSON.parse(decoder.decode(reply)) as Reply;
  }

  /** Like `request`, but throws an exception if the reply is not `ok`. */
  call(request: Request): Reply {
    const reply = this.request(request);
    if (!reply.ok) throw new Error(reply.error);
    return reply;
  }

  /** The screen pixels (RGB565), read-only; `null` without a device. Valid until the next request. */
  framebuffer(): Uint16Array | null {
    const pointer = this.wasm.nwasabi_framebuffer_ptr();
    if (!pointer) return null;
    return new Uint16Array(this.wasm.memory.buffer, pointer, this.wasm.nwasabi_framebuffer_len());
  }

  /**
   * The screen as RGBA (4 bytes per pixel, 320×240, row by row): into `target` if one is given
   * (for example an `ImageData`), otherwise into a new buffer. `null` if there is no device.
   */
  rgba(target?: RgbaTarget): Uint8ClampedArray | null {
    const pixels = this.framebuffer();
    if (!pixels) return null;
    const out = target?.data ?? new Uint8ClampedArray(pixels.length * 4);
    for (let i = 0; i < pixels.length; i++) {
      const p = pixels[i] ?? 0;
      const r = (p >> 11) & 31;
      const g = (p >> 5) & 63;
      const b = p & 31;
      out[i * 4] = (r << 3) | (r >> 2);
      out[i * 4 + 1] = (g << 2) | (g >> 4);
      out[i * 4 + 2] = (b << 3) | (b >> 2);
      out[i * 4 + 3] = 255;
    }
    return out;
  }

  /** Copies the screen into a 320×240 RGBA image (`ImageData`...); false if there is no device. */
  drawTo(image: RgbaTarget): boolean {
    return this.rgba(image) !== null;
  }
}
