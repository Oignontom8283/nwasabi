// The emulation run by the `nwasabi` server (option `--gdb`): in place of the Worker, the page connects to the server by a
// WebSocket and only shows the screen. The messages are those of the Worker (see `worker-protocol.ts` and
// `src/server/remote.rs`): the rest of the page does not know where the emulation runs.

import { toBase64 } from "@nwasabi/js";
import type { Reply, Request } from "@nwasabi/js";
import { GifRecorder } from "./gif.js";
import type { PageApi, PlayerMethod, StatePatch } from "./worker-protocol.js";

const WIDTH = 320;
const HEIGHT = 240;

/** Does the server run the emulation? A page hosted elsewhere (static site) has no server: no. */
export async function serverEmulation(): Promise<boolean> {
  try {
    const reply = await fetch("__nwasabi/emulation", { cache: "no-store" });
    return reply.ok && (await reply.json()).server === true;
  } catch {
    return false;
  }
}

/** Bytes cannot travel in JSON: they go as base64 (`{"$bytes": …}`), decoded by the server. */
function encode(value: unknown): unknown {
  return value instanceof Uint8Array ? { $bytes: toBase64(value) } : value;
}

/** The server, offering the same functions as the Worker (`WorkerApi`), all asynchronous. */
export function connectRemote() {
  let socket: WebSocket | null = null;
  let page: PageApi | null = null;
  let nextId = 1;
  const pending = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>();
  // The screen, drawn here from the pixels the server sends: the capture and the GIF are made from it.
  const canvas = new OffscreenCanvas(WIDTH, HEIGHT);
  const context = canvas.getContext("2d");
  const image = context?.createImageData(WIDTH, HEIGHT) ?? null;
  let recorder: GifRecorder | null = null;

  function screen(buffer: ArrayBuffer): void {
    if (!context || !image) return;
    const pixels = new Uint16Array(buffer);
    const out = image.data;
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
    context.putImageData(image, 0, 0);
    recorder?.add(out, performance.now());
    void createImageBitmap(canvas).then((bitmap) => page?.screen(bitmap));
  }

  function receive(event: MessageEvent): void {
    if (event.data instanceof ArrayBuffer) {
      screen(event.data);
      return;
    }
    const message = JSON.parse(String(event.data)) as { id?: number; result?: unknown; error?: string; state?: StatePatch };
    if (message.state) page?.state(message.state);
    const waiting = message.id !== undefined ? pending.get(message.id) : undefined;
    if (!waiting) return;
    pending.delete(message.id!);
    if (message.error !== undefined) waiting.reject(new Error(message.error));
    else waiting.resolve(message.result ?? null);
  }

  function send(message: Record<string, unknown>): Promise<unknown> {
    if (!socket || socket.readyState !== WebSocket.OPEN) return Promise.reject(new Error("no connection to the server"));
    const id = nextId++;
    socket.send(JSON.stringify({ ...message, id }));
    return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
  }

  return {
    init(_wasmUrl: string, remotePage: PageApi): Promise<true> {
      page = remotePage;
      const url = new URL("__nwasabi/remote", location.href);
      url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
      socket = new WebSocket(url);
      socket.binaryType = "arraybuffer";
      socket.onmessage = receive;
      socket.onclose = () => {
        for (const waiting of pending.values()) waiting.reject(new Error("connection to the server lost"));
        pending.clear();
        page?.state({ error: "connection to the server lost", running: false });
      };
      return new Promise((resolve, reject) => {
        socket!.onopen = () => resolve(true);
        socket!.onerror = () => reject(new Error("cannot connect to the server"));
      });
    },
    player: (method: PlayerMethod, args: unknown[]) => send({ op: "player", method, args: args.map(encode) }),
    request: (request: Request, quiet: boolean) => send({ op: "request", request, quiet }) as Promise<Reply>,
    kept: (document: unknown) => send({ op: "kept", document }).then(() => undefined),
    capture: (): Promise<Blob | null> => canvas.convertToBlob({ type: "image/png" }).catch(() => null),
    record(action: "start" | "stop"): Promise<boolean | Uint8Array | null> {
      if (action === "start") {
        recorder = new GifRecorder(WIDTH, HEIGHT);
        if (image) recorder.add(image.data, performance.now());
        return Promise.resolve(true);
      }
      const gif = recorder && recorder.frames > 0 ? recorder.finish() : null;
      recorder = null;
      return Promise.resolve(gif);
    },
  };
}
