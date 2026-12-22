// The GDB server seen from the page: with `nwasabi --gdb`, the server runs the emulation and a debugger (GDB, LLDB, VS Code…)
// connects to it directly. The page only says whether it accepts a debugger (nothing is driven until the user enables it, or
// the server was started with `--gdb-accept`).

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";

export const gdb = reactive({
  /** The server was started with `--gdb`. */
  available: false,
  /** Port debuggers connect to. */
  port: 0,
  /** A debugger is accepted (by this page, another one, or the server's option); never remembered from one visit to the next. */
  enabled: false,
  /** Accepted by the server's option (`--gdb-accept`): the page cannot refuse it. */
  forced: false,
  /** Number of debuggers connected. */
  clients: 0,
  error: "",
});

/** Asks the server: does it offer the GDB server? Outside the Nwasabi server (static site), no. */
export async function probeGdb(): Promise<void> {
  try {
    const reply = await fetch("__nwasabi/gdb", { cache: "no-store" });
    const status = reply.ok ? await reply.json() : { enabled: false };
    gdb.available = status.enabled === true;
    gdb.port = Number(status.port ?? 0);
    gdb.clients = Number(status.clients ?? 0);
    gdb.enabled = status.attached === true;
    gdb.forced = status.forced === true;
  } catch {
    gdb.available = false;
  }
}

/** Accepts a debugger or not. Accepted, the page's own run stops: the debugger drives the device. */
export function setGdb(emulator: Emulator, on: boolean): void {
  if (on === gdb.enabled) return;
  gdb.enabled = on;
  gdb.error = "";
  if (on) void emulator.stop();
  fetch("__nwasabi/gdb/accept", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ on }) }).catch(
    (error: Error) => (gdb.error = error.message),
  );
}
