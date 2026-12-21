// The messages between the page and the thread that runs the emulation (`emulator.worker.ts`).
// The emulation takes almost a whole processor when the application computes without waiting: on the page's thread,
// it would freeze the whole interface. It therefore runs in a Worker; the page talks to it with these messages and receives
// the changes of the player's state in return. The screen is drawn by the Worker itself (OffscreenCanvas), then sent to the page frame by frame.

import type { PlayerState, Reply, Request } from "@nwasabi/js";

/** The player state fields that changed, plus the speed measurements the Worker adds. */
export type StatePatch = Partial<PlayerState> & {
  /** Millions of emulated instructions per second, measured over the last half second (0 when paused). */
  mips?: number;
  /** The emulation could not keep up with the emulated model during the last half second. */
  slow?: boolean;
};

/** The player methods the page can call. */
export type PlayerMethod =
  | "load"
  | "restart"
  | "stepFrame"
  | "runWithoutData"
  | "changeModel"
  | "setSpeed"
  | "setCustomMhz"
  | "start"
  | "stop"
  | "key"
  | "bump"
  | "draw"
  | "dump"
  | "restore";

/** What the page offers the Worker: it calls it to give the changes of state and the screen. */
export interface PageApi {
  /** The player state fields that changed since the last call. */
  state(patch: StatePatch): void;
  /** The screen, to draw in the page's canvas (the Worker transfers it: the page must close it). */
  screen(bitmap: ImageBitmap): void;
}

/** What the Worker offers the page: functions it calls like its own (`comlink` handles the messages). */
export interface WorkerApi {
  /** Loads the WebAssembly module and prepares the player; `page` then receives the state and the screen. */
  init(wasmUrl: string, page: PageApi): Promise<true>;
  /** Calls a player method. */
  player(method: PlayerMethod, args: unknown[]): unknown;
  /** Sends a request to the module; `quiet`: an error is not shown by the player. */
  request(request: Request, quiet: boolean): Reply;
  /** The files to put back in each new device (`.nfs`), or `null`. */
  kept(document: unknown | null): void;
  /** The screen as a PNG image. */
  capture(): Promise<Blob | null>;
  /** Screen recording as a GIF: `start` begins it (returns `false` if impossible), `stop` ends it and returns the file. */
  record(action: "start" | "stop"): boolean | Uint8Array | null;
}

export type { Reply };
