// The emulator's run loop, in a browser as well as in Node.js.
//
// Nothing here assumes a browser: the pace comes from a `Scheduler` (by default `requestAnimationFrame`
// if it exists, otherwise 60 Hz timers) and the screen comes out as raw pixels (`onFrame`,
// `framebuffer()`, `rgba()`); drawing into a canvas (`attach`) is only a convenience.
//
// The core never sleeps: this loop is what makes time pass. At each frame (~60 Hz), it runs the application until its next frame (`wait_for_vblank`) and
// draws the screen. It also handles keys (a press shorter than a frame is extended) and
// resuming applications that wait for a key.

import { Nwasabi, fromBase64, toBase64, SCREEN_HEIGHT, SCREEN_WIDTH } from "./nwasabi.js";
import type { Reply, Request, RgbaTarget, WasmSource } from "./nwasabi.js";
import type { KeyName } from "./keys.js";
import { InputMapper } from "./input.js";
import { KeyMap } from "./keymap.js";

export type Model = "n0110" | "n0115" | "n0120";
/** Firmware layout: `"24"` (devices that were surveyed, Epsilon 23–24) or `"26.4.0"`. */
export type Firmware = "24" | "26.4.0";

/**
 * Speed of the emulated processor:
 * - `"model"`: the model's frequency (192 MHz on N0110 and N0115, 540 MHz on N0120);
 * - `"custom"`: the `customMhz` frequency;
 * - `"max"`: no limit, the application runs as fast as possible (it is still paced by the screen
 *   frames: 60 per second).
 */
export type SpeedMode = "model" | "custom" | "max";

/** Initial custom frequency, in MHz: that of the N0110. */
export const DEFAULT_CUSTOM_MHZ = 192;

/** Why execution stopped last time (`stop` field of the `run` reply). */
export interface StopInfo {
  kind: string;
  [field: string]: unknown;
}

/** The state read by the UI. It can be "reactive" (Vue, Svelte...): the player modifies it in place. */
export interface PlayerState {
  loaded: boolean;
  running: boolean;
  model: Model;
  firmware: Firmware;
  /** Processor speed (see `SpeedMode`). */
  speed: SpeedMode;
  /** Frequency in MHz of the `"custom"` mode; ignored in the other modes. */
  customMhz: number;
  /** Frequency currently applied, in MHz; `null` when speed is not limited. Given by the module. */
  limitMhz: number | null;
  appName: string;
  stop: StopInfo | null;
  frames: number;
  instructions: number;
  error: string;
  stdout: string;
  /** Simulation time elapsed since the application started, in milliseconds (updated at each frame). */
  timeMs: number;
  /** Name of the key mapping in effect (`null`: unnamed, or the default one). */
  keymapName: string | null;
  /** The application asks for external data that was not given (it is not started). */
  needsData: boolean;
  /** Increases when derived views (files, memory...) must refresh. */
  revision: number;
  /**
   * How many times the emulation could not keep up with the emulated processor: the frame's real time ran out while the application
   * still had instructions to run (it then runs slower than on the real calculator). With no speed
   * limit, it does not change.
   */
  capHits: number;
}

/** What paces the player: the time, and "call me back at the next frame". */
export interface Scheduler {
  /** Current time in milliseconds (any origin, but increasing). */
  now(): number;
  /** Asks for a call of `callback(time)` at the next frame. */
  request(callback: (time: number) => void): unknown;
  /** Cancels a request made by `request`. */
  cancel(handle: unknown): void;
}

/**
 * The default scheduler: `requestAnimationFrame` when it exists (browser), otherwise
 * timers (`setTimeout`) at about 60 Hz, for example in Node.js.
 */
export function defaultScheduler(): Scheduler {
  const g = globalThis as unknown as {
    requestAnimationFrame?: (callback: (time: number) => void) => unknown;
    cancelAnimationFrame?: (handle: unknown) => void;
    performance?: { now(): number };
  };
  const now = () => (g.performance ? g.performance.now() : Date.now());
  if (typeof g.requestAnimationFrame === "function" && typeof g.cancelAnimationFrame === "function") {
    return {
      now,
      request: (callback) => g.requestAnimationFrame!(callback),
      cancel: (handle) => g.cancelAnimationFrame!(handle),
    };
  }
  return {
    now,
    request: (callback) => setTimeout(() => callback(now()), FRAME_MS),
    cancel: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
  };
}

/** A 2D canvas, or anything that looks like one (`HTMLCanvasElement`, `OffscreenCanvas`, `node-canvas`...). */
export interface CanvasLike {
  getContext(type: "2d"): {
    createImageData(width: number, height: number): RgbaTarget;
    putImageData(image: never, x: number, y: number): void;
  } | null;
}

/** A raw screen frame. The arrays are only valid during the listener call. */
export interface Frame {
  width: number;
  height: number;
  /** Pixels in RGB565 (16 bits: 5 red, 6 green, 5 blue), row by row, as the device has them. */
  rgb565: Uint16Array;
  /** The same pixels as 8-bit RGBA (a new buffer at each call). */
  rgba(): Uint8ClampedArray;
  /** Simulation time elapsed, in milliseconds. */
  timeMs: number;
}

export interface PlayerOptions {
  /** What paces the loop; `defaultScheduler()` by default. Useful for tests or another frame engine. */
  scheduler?: Scheduler;
  /** Called at each frame with the raw screen pixels (see also `Player.onFrame`). */
  onFrame?: (frame: Frame) => void;
  /** State to use (for example a reactive object); otherwise a plain object. */
  state?: PlayerState;
  /** Initial processor speed (default: `"model"`). */
  speed?: SpeedMode;
  /** Initial frequency of the `"custom"` mode, in MHz (default: `DEFAULT_CUSTOM_MHZ`). */
  customMhz?: number;
  /** Initial key mapping (default: `KeyMap.default()`). */
  keymap?: KeyMap;
  /**
   * Most real time spent emulating per frame, in milliseconds (default: 12). On the page's thread, the rest
   * of the frame is left to the UI; in a Worker, the whole frame can be given to the emulation.
   */
  maxWallMs?: number;
  /** Most instructions per browser frame (default: 2 million). */
  slice?: number;
  /**
   * Maximum real time given to the application for a single frame, in milliseconds (default: 250).
   * A very late frame (overloaded machine, debugger...) is brought down to this value: it is only
   * a safeguard. Pausing (hidden tab, button...) is up to the host application, which calls
   * `stop()` and `start()`.
   */
  maxElapsedMs?: number;
}

/** Duration of a calculator frame (60 Hz), in milliseconds. */
const FRAME_MS = 1000 / 60;
/** Default safeguard against a very late frame (see `PlayerOptions.maxElapsedMs`). */
const DEFAULT_MAX_ELAPSED_MS = 250;
/** Safeguard: maximum number of successive runs within one browser frame. */
const MAX_RUNS_PER_TICK = 1000;
/** Most real time spent running the application in one browser frame (ms), so as not to freeze the page. */
const MAX_SPEED_WALL_MS = 12;

/** Most instructions per browser frame (beyond that, we yield so as not to freeze the page). */
const DEFAULT_SLICE = 2_000_000;

export class Player {
  readonly nwasabi: Nwasabi;
  readonly state: PlayerState;
  private readonly slice: number;
  private readonly maxWallMs: number;
  private readonly maxElapsedMs: number;
  private readonly scheduler: Scheduler;
  private readonly listeners = new Set<(frame: Frame) => void>();
  private canvas: CanvasLike | null = null;
  private image: RgbaTarget | null = null;
  private last = 0;
  private frame: unknown = null;
  /** Browser frames spent running: paces re-reading the standard output (one time in ten). */
  private ticks = 0;
  private nwa: Uint8Array | null = null;
  private data: Uint8Array | null = null;
  /** `.nfd` document: bytes to place in flash next to the application (see `docs/en/reference/formats/nfd.md`). */
  private flash: unknown = null;
  private readonly pressed = new Set<KeyName>();
  // A key released before the application could read it (a press shorter than a frame)
  // stays pressed until the next frame.
  private readonly sampled = new Set<KeyName>();
  private readonly deferred = new Set<KeyName>();
  /** Computer keyboard and touch gestures, mapped to calculator keys (see `KeyMap`). */
  readonly input: InputMapper;

  /** The initial state of a player (make it reactive before passing it to `create`, if needed). */
  static initialState(): PlayerState {
    return {
      loaded: false,
      running: false,
      model: "n0110",
      firmware: "24",
      speed: "model",
      customMhz: DEFAULT_CUSTOM_MHZ,
      limitMhz: null,
      appName: "",
      stop: null,
      frames: 0,
      instructions: 0,
      error: "",
      stdout: "",
      timeMs: 0,
      keymapName: null,
      needsData: false,
      revision: 0,
      capHits: 0,
    };
  }

  private constructor(nwasabi: Nwasabi, options: PlayerOptions) {
    this.nwasabi = nwasabi;
    this.state = options.state ?? Player.initialState();
    this.scheduler = options.scheduler ?? defaultScheduler();
    if (options.onFrame) this.listeners.add(options.onFrame);
    if (options.speed) this.state.speed = options.speed;
    if (options.customMhz !== undefined) this.state.customMhz = options.customMhz;
    this.input = new InputMapper(this, options.keymap ?? KeyMap.default());
    this.state.keymapName = this.input.keymap.name;
    this.slice = options.slice ?? DEFAULT_SLICE;
    this.maxWallMs = options.maxWallMs ?? MAX_SPEED_WALL_MS;
    this.maxElapsedMs = options.maxElapsedMs ?? DEFAULT_MAX_ELAPSED_MS;
  }

  /** Loads the WebAssembly module (to be provided, see `Nwasabi.load`) and creates an empty device. */
  static async create(wasm: WasmSource, options: PlayerOptions = {}): Promise<Player> {
    const player = new Player(await Nwasabi.load(wasm), options);
    player.newDevice();
    return player;
  }

  /** The speed fields to attach to the requests that create the device. */
  private speedFields(): { speed: SpeedMode; mhz: number } {
    return { speed: this.state.speed, mhz: this.state.customMhz };
  }

  /** Remembers the applied frequency that the module reports in its reply. */
  private readSpeed(reply: Reply): void {
    if (reply.ok && "limit_mhz" in reply) this.state.limitMhz = (reply.limit_mhz as number | null) ?? null;
  }

  /** Creates an empty device of the chosen model and speed. */
  private newDevice(): Reply {
    const reply = this.nwasabi.request({
      cmd: "new",
      model: this.state.model,
      firmware: this.state.firmware,
      clock: "host",
      ...this.speedFields(),
    });
    this.readSpeed(reply);
    return reply;
  }

  /** Chooses the processor speed; it applies immediately, without restarting the application. */
  setSpeed(speed: SpeedMode): void {
    const previous = this.state.speed;
    this.state.speed = speed;
    if (!this.pushSpeed()) this.state.speed = previous;
  }

  /** Changes the frequency of the `"custom"` mode (in MHz); no effect while another mode is chosen. A value rejected by the module (outside 1 to 100,000) is ignored. */
  setCustomMhz(mhz: number): void {
    const previous = this.state.customMhz;
    this.state.customMhz = mhz;
    if (!this.pushSpeed()) this.state.customMhz = previous;
  }

  private pushSpeed(): boolean {
    const reply = this.nwasabi.request({ cmd: "speed", ...this.speedFields() });
    if (reply.ok) this.readSpeed(reply);
    else this.state.error = reply.error ?? "speed rejected";
    return reply.ok;
  }

  /** Sends a request to the module; errors are kept in `state.error`. */
  call(request: Request): Reply {
    const reply = this.nwasabi.request(request);
    if (!reply.ok) this.state.error = reply.error ?? "unknown error";
    return reply;
  }

  /** Draws the screen into this canvas (320×240) at each frame. Optional: the raw pixels are available without a canvas. */
  attach(canvas: CanvasLike): void {
    this.canvas = canvas;
    this.image = canvas.getContext("2d")?.createImageData(SCREEN_WIDTH, SCREEN_HEIGHT) ?? null;
    this.draw();
  }

  /** Copies the device's screen into the attached canvas, if there is one. */
  draw(): void {
    const context = this.canvas?.getContext("2d");
    if (context && this.image && this.nwasabi.drawTo(this.image)) {
      context.putImageData(this.image as never, 0, 0);
    }
  }

  /** Screen pixels in RGB565 (320×240), valid until the next request to the module; `null` without a device. */
  framebuffer(): Uint16Array | null {
    return this.nwasabi.framebuffer();
  }

  /** Copy of the screen as 8-bit RGBA (320×240×4 bytes); `null` without a device. */
  rgba(): Uint8ClampedArray | null {
    return this.nwasabi.rgba();
  }

  /**
   * Receives each raw screen frame, at the simulation's pace (at the end of each loop step).
   * Returns the function that removes the listener.
   */
  onFrame(listener: (frame: Frame) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private emitFrame(): void {
    if (this.listeners.size === 0) return;
    const rgb565 = this.nwasabi.framebuffer();
    if (!rgb565) return;
    const frame: Frame = {
      width: SCREEN_WIDTH,
      height: SCREEN_HEIGHT,
      rgb565,
      rgba: () => this.nwasabi.rgba() ?? new Uint8ClampedArray(0),
      timeMs: this.state.timeMs,
    };
    for (const listener of this.listeners) listener(frame);
  }

  /**
   * Simulation time elapsed since the application started, in milliseconds, at the moment of
   * the call. This is the time the application itself sees (`timing_millis`). It keeps
   * running while the application sleeps and stays frozen while the player is paused.
   */
  time(): number {
    const reply = this.nwasabi.request({ cmd: "time" });
    return reply.ok ? (reply.time_us as number) / 1000 : this.state.timeMs;
  }

  /** Signals that derived views must refresh. */
  bump(): void {
    this.state.revision++;
  }

  /** Loads an application (with its external data and any flash bytes) then starts it. */
  load(nwa: Uint8Array, name: string, data: Uint8Array | null = null, flash: unknown = null): boolean {
    this.nwa = nwa;
    this.data = data;
    this.flash = flash;
    this.state.appName = name;
    return this.restart();
  }

  /** Restarts the loaded application from the beginning. */
  restart(): boolean {
    if (!this.nwa) return false;
    this.stop();
    const state = this.state;
    state.error = "";
    state.stdout = "";
    state.frames = 0;
    state.timeMs = 0;
    this.pressed.clear();
    this.sampled.clear();
    this.deferred.clear();
    const request: Request = {
      cmd: "load",
      model: state.model,
      firmware: state.firmware,
      clock: "host", // the application's time is the one this player gives it, never more
      ...this.speedFields(),
      nwa: toBase64(this.nwa),
    };
    if (this.data) request.data = toBase64(this.data);
    if (this.flash) request.nfd = this.flash;
    state.needsData = false;
    const reply = this.call(request);
    if (!reply.ok && !this.data && /external data/i.test(reply.error ?? "")) {
      // The application asks for external data: we wait for it (see `runWithoutData` to go without).
      state.error = "";
      state.needsData = true;
      state.loaded = false;
      this.draw();
      this.bump();
      return false;
    }
    state.loaded = reply.ok;
    this.readSpeed(reply);
    this.draw();
    this.bump();
    if (reply.ok) this.start();
    return reply.ok;
  }

  /** The parts of a state that can be saved (see `dump`). */
  static readonly DUMP_PARTS = ["app", "memory", "fs", "state"] as const;

  /**
   * Saves the device's state (`.nds` document, see `docs/en/reference/formats/nds.md`). The emulation must be paused:
   * the state is taken between two instructions. Returns `null` (and sets `state.error`) otherwise, or if the module refuses.
   */
  dump(parts: readonly string[] = Player.DUMP_PARTS): unknown | null {
    if (!this.state.loaded) return null;
    if (this.state.running) {
      this.state.error = "pause required to save the state";
      return null;
    }
    const reply = this.call({ cmd: "dump", parts: [...parts] });
    if (!reply.ok) return null;
    // The file name is the one the host knows, not the core: we add it (informational field).
    const document = reply.nds as { app?: { file_name?: string } };
    if (document.app && this.state.appName) document.app.file_name = this.state.appName;
    return document;
  }

  /**
   * Replaces the device with the state of an `.nds` document. The emulation stays **paused**: it is up to the caller to
   * resume it (`start()`). Returns `false` (and sets `state.error`) if the document is rejected: the device is then untouched.
   */
  restore(document: unknown): boolean {
    this.stop();
    const reply = this.call({ cmd: "restore", nds: document });
    if (!reply.ok) return false;
    const state = this.state;
    const doc = document as {
      app?: { nwa?: string; data?: string; flash?: unknown; name?: string; file_name?: string };
    };
    if (doc.app?.nwa) {
      this.nwa = fromBase64(doc.app.nwa);
      this.data = doc.app.data !== undefined ? fromBase64(doc.app.data) : null;
      this.flash = doc.app.flash ?? null;
    }
    const app = reply.app as { name?: string } | undefined;
    if (doc.app?.file_name || app?.name) state.appName = doc.app?.file_name ?? app?.name ?? state.appName;
    state.model = String(reply.model).toLowerCase() as Model;
    state.firmware = reply.firmware as Firmware;
    if (reply.speed) state.speed = reply.speed as SpeedMode;
    if (typeof reply.mhz === "number") state.customMhz = reply.mhz;
    this.readSpeed(reply);
    state.error = "";
    state.loaded = true;
    state.stop = null;
    state.frames = (reply.frames as number | undefined) ?? 0;
    const info = this.call({ cmd: "time" });
    state.timeMs = info.ok ? (info.time_us as number) / 1000 : 0;
    const out = this.call({ cmd: "stdout" });
    state.stdout = (out.text as string | undefined) ?? "";
    this.pressed.clear();
    this.sampled.clear();
    this.deferred.clear();
    this.input.releaseAll();
    this.draw();
    this.emitFrame();
    this.bump();
    return true;
  }

  /** Starts the application that asks for external data with an empty set. */
  runWithoutData(): boolean {
    if (!this.nwa) return false;
    return this.load(this.nwa, this.state.appName, new Uint8Array(), this.flash);
  }

  /** Changes the model (and the firmware); restarts the loaded application, if there is one. */
  changeModel(model: Model, firmware: Firmware = this.state.firmware): void {
    this.state.model = model;
    this.state.firmware = firmware;
    if (this.nwa) {
      this.restart();
    } else {
      this.newDevice();
      this.bump();
    }
  }

  /**
   * Advances one frame while paused: runs the application until the next end of frame (or until a wait) and makes
   * 1/60 s pass for it. No effect if the simulation is running or nothing is loaded. Returns `true` if the application advanced.
   */
  stepFrame(): boolean {
    const state = this.state;
    if (!state.loaded || state.running) return false;
    let budget = FRAME_MS;
    for (let runs = 0; runs < 64; runs++) {
      const reply = this.call({ cmd: "run", instructions: this.slice, frames: 1 });
      if (!reply.ok) return false;
      for (const name of this.pressed) this.sampled.add(name);
      for (const name of [...this.deferred]) {
        this.deferred.delete(name);
        this.release(name);
      }
      const stop = reply.stop as StopInfo;
      state.stop = stop;
      state.instructions += reply.instructions as number;
      state.frames += reply.frames as number;
      if (stop.kind === "sleep") {
        const step = Math.min((stop.ms as number) ?? 0, budget);
        this.advance(step);
        budget -= step;
        if (budget > 0) continue;
      }
      if (stop.kind !== "budget") break;
    }
    this.advance(budget);
    state.timeMs = this.time();
    this.draw();
    this.emitFrame();
    this.bump();
    return true;
  }

  start(): void {
    if (!this.state.loaded || this.state.running) return;
    this.state.running = true;
    this.last = this.scheduler.now();
    this.frame = this.scheduler.request((now) => this.tick(now));
  }

  stop(): void {
    this.state.running = false;
    if (this.frame !== null) this.scheduler.cancel(this.frame);
    this.frame = null;
  }

  private advance(ms: number): void {
    if (ms > 0) this.call({ cmd: "advance", us: Math.round(ms * 1000) });
  }

  /**
   * One browser frame. The application only sees the time actually elapsed since the
   * last frame, never more: this time is a "budget" that it consumes by sleeping or by
   * waiting for a key, and whatever is left is given to it at the end. When paused (`stop()`), no time is
   * given to it: for the application, time stops.
   */
  private tick(now: number): void {
    const state = this.state;
    if (!state.running) return;
    // A display faster than 60 Hz: we skip frames to keep the calculator's pace.
    if (now - this.last < FRAME_MS - 1) {
      this.frame = this.scheduler.request((time) => this.tick(time));
      return;
    }
    let budget = Math.max(0, Math.min(now - this.last, this.maxElapsedMs));
    this.last = now;
    const mhz = state.limitMhz;
    const wallStart = this.scheduler.now();
    for (let runs = 0; runs < MAX_RUNS_PER_TICK && state.running; runs++) {
      // With a frequency, the application can only run what the processor does in the time
      // it has left (MHz × microseconds); with no limit, what one slice allows.
      const room = mhz === null ? Infinity : Math.floor(mhz * budget * 1000);
      if (room < 1) {
        this.advance(budget);
        break;
      }
      const reply = this.call({ cmd: "run", instructions: Math.min(this.slice, room), frames: 1 });
      if (!reply.ok) return this.stop();
      for (const name of this.pressed) this.sampled.add(name);
      for (const name of [...this.deferred]) {
        this.deferred.delete(name);
        this.release(name);
      }
      const stop = reply.stop as StopInfo;
      state.stop = stop;
      const executed = reply.instructions as number;
      state.instructions += executed;
      state.frames += reply.frames as number;
      // The time the processor took to run these instructions passes for the application.
      if (mhz !== null && executed > 0) {
        const spent = Math.min(budget, executed / (mhz * 1000));
        this.advance(spent);
        budget -= spent;
      }
      if (stop.kind === "sleep") {
        // The application sleeps: time passes for it, within the budget.
        const wanted = (stop.ms as number) ?? 0;
        const step = Math.min(wanted, budget);
        this.advance(step);
        budget -= step;
        if (budget > 0) continue;
        break;
      }
      // A busy application with no end of frame keeps going as long as it has processor time left (or
      // with no speed limit) and as long as the page is not frozen.
      if (stop.kind === "budget" && (mhz === null || budget > 0) && this.scheduler.now() - wallStart < this.maxWallMs) {
        continue;
      }
      if (stop.kind === "budget" && mhz !== null && budget > 0) state.capHits++;
      this.advance(budget);
      budget = 0;
      if (!["frame", "wait_event", "budget"].includes(stop.kind)) {
        state.running = false; // end, fault, watchpoint, Home...
      }
      break;
    }
    state.timeMs = this.time();
    this.draw();
    this.emitFrame();
    // Count the player's frames, not the application's: an application that writes without ever finishing a frame must
    // have its output refreshed too.
    if (++this.ticks % 10 === 0 || !state.running) {
      const out = this.call({ cmd: "stdout" });
      state.stdout = (out.text as string | undefined) ?? state.stdout;
    }
    if (!state.running) this.bump();
    else this.frame = this.scheduler.request((time) => this.tick(time));
  }

  private release(name: KeyName): void {
    this.pressed.delete(name);
    this.sampled.delete(name);
    this.call({ cmd: "key", key: name, action: "release" });
  }

  /** Replaces the key mapping (computer keyboard and gestures); whatever was held is released. */
  setKeyMap(map: KeyMap): void {
    this.input.setKeyMap(map);
    this.state.keymapName = map.name;
  }

  /** Presses a key (`down`) or releases it. */
  key(name: KeyName, down: boolean): void {
    if (!this.state.loaded) return;
    if (down === this.pressed.has(name)) return;
    if (down) {
      this.pressed.add(name);
      this.deferred.delete(name);
      this.call({ cmd: "key", key: name, action: "press" });
      if (!this.state.running) this.start();
    } else if (this.sampled.has(name)) {
      this.release(name);
    } else {
      this.deferred.add(name);
    }
  }
}
