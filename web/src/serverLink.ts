// Link with the `nwasabi` server (`--nwa`, `--flash`, `--nmk`, `--nfs`, `--nds`): it re-reads its files on each request and gives
// their fingerprint on `__nwasabi/version`. The page compares them once per second; when one has changed, it reloads it
// right away (if the "reload automatically" setting is on) or offers to do it (button, or Ctrl + R).
// A page hosted elsewhere does not have this link: nothing is then watched.

import { reactive } from "vue";

/** What each file reloads: the application (with its data), the mapping, the files, the state. */
export type Part = "app" | "flash" | "nmk" | "nfs" | "nds";
type Stamps = Record<keyof typeof PARTS, string | null>;

const PARTS = { nwa: "app", data: "app", flash: "flash", nmk: "nmk", nfs: "nfs", nds: "nds" } as const;

export const server = reactive<{ active: boolean; stale: Part[]; autoReload: boolean }>({
  /** Does the `nwasabi` server answer? */
  active: false,
  /** The server was started with `--auto-reload`: automatic reload whatever the setting (not remembered). */
  autoReload: false,
  /** What changed on disk without being reloaded. */
  stale: [],
});

const POLL_MS = 1000;
let known: Stamps | null = null; // fingerprints of what is loaded in the page
let latest: Stamps | null = null; // fingerprints seen at the last poll
let timer: ReturnType<typeof setInterval> | undefined;
let onChange: (part: Part) => Promise<void> | void = () => {};
let auto: () => boolean = () => false;

/** A JSON answer from `nwasabi`, or `null` (other server, offline). */
async function json(path: string): Promise<Response | null> {
  try {
    const reply = await fetch(path, { cache: "no-store" });
    return reply.headers.get("content-type")?.includes("application/json") ? reply : null;
  } catch {
    return null;
  }
}

async function stamps(): Promise<Stamps | null> {
  const reply = await json("__nwasabi/version");
  return reply?.ok ? reply.json() : null;
}

/** Snapshot of what the page is about to load; to do before the first load. */
export async function baseline() {
  known = latest = await stamps();
  server.active = known !== null;
  const emulation = server.active ? await json("__nwasabi/emulation") : null;
  server.autoReload = emulation?.ok ? (await emulation.json()).autoReload === true : false;
}

/**
 * Starts watching. `onChange(part)` reloads one part; `autoReload()` says whether the setting is on.
 */
export function watch(change: (part: Part) => Promise<void> | void, autoReload: () => boolean): void {
  onChange = change;
  auto = autoReload;
  clearInterval(timer);
  if (!server.active) return;
  timer = setInterval(poll, POLL_MS);
}

async function poll() {
  if (document.hidden) return;
  const now = await stamps();
  if (!now) return;
  latest = now;
  const keys = Object.keys(PARTS) as Array<keyof typeof PARTS>;
  const changed = [...new Set(keys.filter((key) => now[key] !== known?.[key]).map((key) => PARTS[key]))];
  server.stale = changed;
  if (changed.length && auto()) await reload();
}

/** Reloads everything that changed. */
export async function reload() {
  const parts = [...server.stale];
  if (!parts.length) return;
  known = latest;
  server.stale = [];
  for (const part of parts) await onChange(part);
}

export function stop() {
  clearInterval(timer);
}

/** Reads a server answer: the text, or the error (`{ error }` with code 422), or `null` if the server does not have it. */
export async function fetchPart(path: string): Promise<{ reply: Response } | { error: string } | null> {
  const reply = await json(path);
  if (reply?.ok) return { reply };
  if (reply && reply.status === 422) return { error: (await reply.json()).error };
  return null;
}
