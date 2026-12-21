// The Worker that runs the emulation (see `worker-protocol.ts`). It owns the @nwasabi/js player, the WebAssembly module
// and the screen (an OffscreenCanvas); the page sees only its answers and the state changes.

import * as Comlink from "comlink";
import { GifRecorder } from "./gif.js";
import { Player } from "@nwasabi/js";
import type { Scheduler } from "@nwasabi/js";
import type { PageApi, PlayerMethod, StatePatch, WorkerApi } from "./worker-protocol.js";

const FRAME_MS = 1000 / 60;
/** At most this many instructions per slice: between two slices, the Worker handles the page's messages (keys, requests). */
const SLICE = 100_000;

// The pace: one frame every 1/60 s, but an application that computes without waiting uses the whole frame, then the
// next one starts right away (MessageChannel: no minimum wait of a `setTimeout`). An application that waits for
// the next frame sleeps until then. The Worker has no interface to spare: the whole frame goes to the emulation.
const immediate = new MessageChannel();
const waiting: Array<() => void> = [];
immediate.port1.onmessage = () => waiting.shift()?.();
let lastTick = 0;
const scheduler: Scheduler = {
  now: () => performance.now(),
  request(callback) {
    const token = { cancelled: false, timer: undefined as ReturnType<typeof setTimeout> | undefined };
    const run = () => {
      if (token.cancelled) return;
      lastTick = performance.now();
      callback(lastTick);
    };
    const wait = FRAME_MS - (performance.now() - lastTick) - 0.5;
    if (wait > 1) token.timer = setTimeout(run, wait);
    else {
      waiting.push(run);
      immediate.port2.postMessage(0);
    }
    return token;
  },
  cancel(handle) {
    const token = handle as { cancelled: boolean; timer: ReturnType<typeof setTimeout> | undefined };
    token.cancelled = true;
    clearTimeout(token.timer);
  },
};

/** The page, to give it the state and the screen. */
let page: Comlink.Remote<PageApi> | null = null;
let player: Player | null = null;
let canvas: OffscreenCanvas | null = null;
let kept: unknown = null;
let recorder: GifRecorder | null = null;

/** If a GIF is being recorded, adds the screen as it is now. */
function record(): void {
  if (!recorder || !canvas) return;
  const context = canvas.getContext("2d") as OffscreenCanvasRenderingContext2D | null;
  if (context) recorder.add(context.getImageData(0, 0, canvas.width, canvas.height).data, performance.now());
}
let sent: Record<string, unknown> = {};

let showing = false;
let showAgain = false;
/** Sends the screen to the page. A canvas cannot be shared between threads: we send it an image, and the images that arrive during the send count as one. */
function show(): void {
  if (!canvas) return;
  if (showing) {
    showAgain = true;
    return;
  }
  showing = true;
  createImageBitmap(canvas)
    .then((bitmap) => page?.screen(Comlink.transfer(bitmap, [bitmap])))
    .catch(() => {})
    .finally(() => {
      showing = false;
      if (showAgain) {
        showAgain = false;
        show();
      }
    });
}

/** Do two small simple objects (the stop, for example) have the same fields? */
function shallowEqual(a: Record<string, unknown>, b: unknown): boolean {
  if (typeof b !== "object" || b === null) return false;
  const other = b as Record<string, unknown>;
  const keys = Object.keys(a);
  return keys.length === Object.keys(other).length && keys.every((key) => Object.is(a[key], other[key]));
}

/**
 * The counters that change on every frame (frames, instructions, time) are sent at most ten times per second:
 * the page gains nothing by redrawing sixty times per second for a counter. The rest of the state is sent right away.
 */
const COUNTERS = new Set(["frames", "instructions", "timeMs"]);
const COUNTER_MS = 100;
let counterSentAt = 0;

// Measured speed: instructions executed per real second, sampled every half second.
const STATS_MS = 500;
let statsAt = 0;
let statsInstructions = 0;
let statsHits = 0;
let statsOut: { mips: number; slow: boolean } | null = null;
function measure(state: Record<string, unknown>): void {
  const now = performance.now();
  if (now - statsAt < STATS_MS) return;
  const running = state.running === true;
  const instructions = Number(state.instructions ?? 0);
  const hits = Number(state.capHits ?? 0);
  statsOut = {
    mips: running && statsAt > 0 ? Math.max(0, Math.round(((instructions - statsInstructions) / (now - statsAt)) / 100) / 10) : 0,
    slow: running && hits !== statsHits,
  };
  statsAt = now;
  statsInstructions = instructions;
  statsHits = hits;
}

/** Sends the page the state fields that changed. */
function flush(): void {
  if (!player) return;
  const state = player.state as unknown as Record<string, unknown>;
  state.timeMs = player.time();
  measure(state);
  const patch: Record<string, unknown> = {};
  if (statsOut) {
    for (const [key, value] of Object.entries(statsOut)) if (!Object.is(sent[key], value)) patch[key] = value;
    statsOut = null;
  }
  const counters = performance.now() - counterSentAt >= COUNTER_MS;
  for (const [key, value] of Object.entries(state)) {
    if (COUNTERS.has(key) && !counters) continue;
    if (key === "keymapName") continue; // the key mapping lives in the page
    const before = sent[key];
    const same = typeof value === "object" && value !== null ? shallowEqual(value as Record<string, unknown>, before) : Object.is(value, before);
    if (!same) patch[key] = value;
  }
  if (Object.keys(patch).length === 0) return;
  if (counters) counterSentAt = performance.now();
  sent = { ...sent, ...patch };
  void page?.state(patch as StatePatch);
}

/**
 * The calculator's files pass from one device to the next: loading another application, restarting it or changing model
 * creates a new device, and it takes over the old one's files (collected just before). The files kept by the page are used
 * only at the start, for the very first device.
 */
let carried: unknown = null;
let keptApplied = false;

/** Collects the files of the current device, before a new one replaces it. */
function carryFiles(): void {
  if (!player) return;
  const exported = player.nwasabi.request({ cmd: "fs_export" });
  if (exported.ok) carried = exported.nfs;
}

/** In every new device (with or without an application), the taken-over files are put back, before the first frame. */
function restoreFiles(): void {
  const document = carried ?? kept;
  if (document && player) player.nwasabi.request({ cmd: "fs_import", nfs: document, replace: true });
}

/**
 * Breakpoints follow the application from one device to the next: restarting, changing model or reloading the same application puts
 * them back before the first instruction, as in a desktop debugger. Another application forgets them.
 */
let breakpoints: Array<{ address: number; condition?: unknown }> = [];
let breakpointsApp = "";
const BREAK_COMMANDS = new Set(["break", "unbreak", "break_line", "unbreak_line", "break_function"]);

/** Collects the breakpoints of the current device, after a command that changes them. */
function noteBreakpoints(): void {
  if (!player) return;
  const reply = player.nwasabi.request({ cmd: "breaks" });
  if (reply.ok) breakpoints = (reply.details as typeof breakpoints) ?? [];
}

/** In every new device, the known breakpoints are put back. */
function restoreBreakpoints(): void {
  if (!player) return;
  for (const b of breakpoints) player.nwasabi.request({ cmd: "break", address: b.address, condition: b.condition ?? null });
}

const NEW_DEVICE: ReadonlySet<PlayerMethod> = new Set(["load", "restart", "runWithoutData", "changeModel"]);

const NOT_READY = "emulator not ready yet";

const api: WorkerApi = {
  async init(wasmUrl, remote) {
    page = remote as unknown as Comlink.Remote<PageApi>; // what the page gave to `Comlink.proxy`: its functions become asynchronous here
    const wasm = await fetch(wasmUrl);
    // The screen: the player draws into a canvas of the Worker, each frame of which is then sent to the page (see `show`).
    canvas = new OffscreenCanvas(320, 240);
    player = await Player.create(wasm, { scheduler, slice: SLICE, maxWallMs: FRAME_MS });
    player.attach(canvas as never);
    restoreFiles();
    player.onFrame(() => {
      record();
      show();
      flush();
    });
    setInterval(flush, 250); // the application's time keeps running even without a new frame
    flush();
    return true;
  },

  kept(document) {
    kept = document;
    // The first time (at startup), the kept files go into the device already there; then, changing the setting must not
    // overwrite the current device's files with an older copy.
    if (!keptApplied) restoreFiles();
    keptApplied = true;
    flush();
  },

  request(request, quiet) {
    if (!player) throw new Error(NOT_READY);
    try {
      const result = quiet ? player.nwasabi.request(request) : player.call(request);
      if (BREAK_COMMANDS.has(String(request.cmd))) noteBreakpoints();
      return result;
    } finally {
      flush();
    }
  },

  player(name, args) {
    if (!player) throw new Error(NOT_READY);
    try {
      const method = (player as unknown as Record<string, (...args: unknown[]) => unknown>)[name];
      if (NEW_DEVICE.has(name)) carryFiles();
      if (name === "load") {
        // Another application: its breakpoints are not those of the previous one.
        const appName = String(args[1] ?? "");
        if (appName !== breakpointsApp) breakpoints = [];
        breakpointsApp = appName;
      }
      const result = method?.apply(player, args);
      if (NEW_DEVICE.has(name)) {
        restoreFiles();
        restoreBreakpoints();
      }
      show();
      return result;
    } finally {
      flush();
    }
  },

  record(action) {
    if (action === "start") {
      recorder = canvas ? new GifRecorder(canvas.width, canvas.height) : null;
      record();
      return recorder !== null;
    }
    const gif = recorder && recorder.frames > 0 ? recorder.finish() : null;
    recorder = null;
    return gif;
  },

  async capture() {
    return canvas ? await canvas.convertToBlob({ type: "image/png" }).catch(() => null) : null;
  },
};

Comlink.expose(api);
