// Link between the emulator and the Vue interface. The emulation runs in a Worker (`emulator.worker.ts`) so it never
// freezes the page: here we keep only the reactive state (updated by what the Worker sends), the key mapping and
// the inputs (keyboard, mouse, fingers), which depend on the page. Talking to the module is therefore asynchronous.

import * as Comlink from "comlink";
import { inject, reactive } from "vue";
import { InputMapper, KeyMap, Player } from "@nwasabi/js";
import type { Firmware, KeyName, Model, PlayerState, Reply, Request, SpeedMode } from "@nwasabi/js";
// The WebAssembly module built locally (see vite.config.ts): we do not use the one from @nwasabi/wasm.
import wasmUrl from "nwasabi.wasm?url";
import type { PageApi, PlayerMethod, WorkerApi } from "./worker-protocol.js";
import { connectRemote, serverEmulation } from "./remoteEmulation.js";

export function useEmulator() {
    // `keymapVersion` changes with each new key mapping: the views that display it follow it.
  const state = reactive({ ...Player.initialState(), ready: false, deviceSeq: 0, keymapVersion: 0, mips: 0, slow: false, server: false });

  let worker: Worker | null = null;
    /** The Worker's functions, called like our own (`comlink` sends the messages and returns the answers). */
  let remote: Comlink.Remote<WorkerApi> | null = null;
  let canvas: HTMLCanvasElement | null = null;
  let detachPointer: (() => void) | null = null;

    // The inputs: the mapping stays in the page; what comes out is sent to the Worker as a calculator key.
  const input = new InputMapper({ key: (name, down) => void player("key", name, down) }, KeyMap.default());
  state.keymapName = input.keymap.name;

    /** The Worker, or an error if it is not ready yet. */
  function rpc(): Comlink.Remote<WorkerApi> {
    if (!remote) throw new Error("emulator not ready yet");
    return remote;
  }

    /** What the Worker calls: state changes and the screen. */
  const pageApi: PageApi = {
    state(patch) {
      Object.assign(state, patch);
    },
    screen(bitmap) {
      canvas?.getContext("2d")?.drawImage(bitmap, 0, 0);
      bitmap.close();
    },
  };

    /** Calls a method of the player, in the Worker. Errors go to `state.error`. */
  function player<T = unknown>(method: PlayerMethod, ...args: unknown[]): Promise<T | undefined> {
    return (async () => (await rpc().player(method, args)) as T)().catch((error: Error) => {
      state.error = error.message;
      return undefined;
    });
  }

  async function init(): Promise<void> {
    // With `nwasabi --gdb`, the server runs the emulation: the page connects to it instead of starting its Worker.
    if (await serverEmulation()) {
      remote = connectRemote() as unknown as Comlink.Remote<WorkerApi>;
      await remote.init("", pageApi);
      state.server = true;
      state.ready = true;
      if (canvas) void player("draw");
      return;
    }
    if (typeof Worker === "undefined") throw new Error("this browser cannot start a Worker");
    worker = new Worker(new URL("./emulator.worker.ts", import.meta.url), { type: "module" });
    remote = Comlink.wrap<WorkerApi>(worker);
    worker.onerror = (event) => {
      state.error = event.message || "emulator error";
    };
    const wasm = new URL(wasmUrl, location.href).href;
    await rpc().init(wasm, Comlink.proxy(pageApi));
    state.ready = true;
    if (canvas) void player("draw");
  }

    /** Touch gestures happen on the screen: we plug the mapping in as soon as we have the target. */
  function attach(element: HTMLCanvasElement, gestures: HTMLElement = element): void {
    canvas = element;
    if (state.ready) void player("draw"); // the screen already drawn by the Worker goes into this canvas
    if (!detachPointer) detachPointer = input.attachPointer(gestures);
  }

    /** Sends a request to the module; errors are kept in `state.error`. */
    /** A new device replaces the old one: what is compared from one device to the next (the files' "generation") starts again from zero. */
  const newDevice = <T>(done: Promise<T>): Promise<T> => done.finally(() => void state.deviceSeq++);

    /** Called after any change to the calculator's files by the user: persistence copies them right away. */
  let filesChanged: () => void = () => {};
  const onFilesChanged = (callback: () => void): void => void (filesChanged = callback);
  const WRITES = new Set(["fs_write", "fs_remove", "fs_rename", "fs_import"]);

  const call = (request: Request): Promise<Reply> =>
    (async () => await rpc().request(request, false))().then(
      (reply) => {
        if (reply.ok && WRITES.has(String(request.cmd))) filesChanged();
        return reply;
      },
      (error: Error) => ({ ok: false, error: error.message }),
    );

    /** Like `call`, but an error is not shown: for the views' periodic reads. */
  const quiet = (request: Request): Promise<Reply> =>
    (async () => await rpc().request(request, true))().catch((error: Error) => ({ ok: false, error: error.message }));

    /** The key mapping in effect. */
  const keymap = (): KeyMap => input.keymap;

  function setKeyMap(map: KeyMap): void {
    input.setKeyMap(map);
    state.keymapName = map.name;
    state.keymapVersion++;
  }

    /** Plugs in the computer keyboard (see `InputMapper.attachKeyboard`); returns the function that unplugs it. */
  const attachKeyboard = (target: Window, ignore?: (event: KeyboardEvent) => boolean): (() => void) => input.attachKeyboard(target, ignore);

    /** A calculator key pressed or released by a click on the screen, outside the mapping. */
  const press = (name: KeyName, down: boolean): void => void player("key", name, down);

    /** The files to put back in each new device (the ones kept in the browser), or `null`. */
  const setKept = (document: unknown): void => void remote?.kept(document);

    /** The screen as a PNG image (the Worker draws it: the page does not have its pixels). */
  const capture = (): Promise<Blob | null> => (async () => await rpc().capture())().catch(() => null);

    /** Starts recording the screen as a GIF; `false` if impossible. */
  const startRecording = (): Promise<boolean> => (async () => (await rpc().record("start")) as boolean)().catch(() => false);
    /** Ends the recording and returns the GIF file (`null` if empty). */
  const stopRecording = (): Promise<Uint8Array | null> => (async () => (await rpc().record("stop")) as Uint8Array | null)().catch(() => null);

  return {
    state,
    init,
    call,
    quiet,
    onFilesChanged,
    attach,
    keymap,
    setKeyMap,
    attachKeyboard,
    press,
    setKept,
    capture,
    startRecording,
    stopRecording,
    load: (nwa: Uint8Array, name: string, data: Uint8Array | null = null, flash: unknown = null) => newDevice(player<boolean>("load", nwa, name, data, flash)),
    restart: () => newDevice(player<boolean>("restart")),
    stepFrame: () => player<boolean>("stepFrame"),
    runWithoutData: () => newDevice(player<boolean>("runWithoutData")),
    changeModel: (model: Model, firmware?: Firmware) => newDevice(player("changeModel", model, firmware)),
    setSpeed: (speed: SpeedMode) => player("setSpeed", speed),
    setCustomMhz: (mhz: number) => player("setCustomMhz", mhz),
    start: () => player("start"),
    stop: () => player("stop"),
    bump: () => player("bump"),
        /** Redraws the device's screen (after going back in time, for example). */
    draw: () => player("draw"),
    dump: (parts: readonly string[]) => player<unknown>("dump", parts),
    restore: (document: unknown) => newDevice(player<boolean>("restore", document)),
        /** Replaces the state of a field that belongs to the page only (the Worker does not touch it). */
    patch: (fields: Partial<PlayerState>) => Object.assign(state, fields),
  };
}

/** The emulator as the views receive it. */
export type Emulator = ReturnType<typeof useEmulator>;

/** The emulator provided by `App.vue`. */
export function useEmu(): Emulator {
  const emulator = inject<Emulator>("emulator");
  if (!emulator) throw new Error("emulator not provided");
  return emulator;
}
