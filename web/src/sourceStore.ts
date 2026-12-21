// Source-level debugging: what the core says about the application's DWARF information (files, lines, stack, variables),
// and the text of the source files, which the browser cannot read by itself: the user gives them (pick or drag and drop),
// and they are kept in the site's storage, per application.

import { reactive } from "vue";
import type { Emulator } from "./emulator.js";
import { idbGet, idbSet } from "./idb.js";

export interface SourceFile {
  id: number;
  path: string;
}

export interface FrameInfo {
  index: number;
  pc: number;
  function?: string;
  symbol?: string;
  file?: number;
  path?: string;
  line?: number;
  estimated?: boolean;
}

/** A value read by the core: its summary, and its fields or elements. */
export interface VarValue {
  name?: string;
  type: string;
  value: string;
  address?: number;
  size: number;
  children?: VarValue[];
  count?: number;
  param?: boolean;
  pointer?: number;
}

export const source = reactive({
  /** The application has source-level debug information. */
  available: false,
  files: [] as SourceFile[],
  /** Text of the files already given, by DWARF path. */
  texts: {} as Record<string, string>,
  /** The displayed file. */
  current: null as string | null,
  /** The selected stack frame (0: the current instruction). */
  frame: 0,
  /** The lines that have code, by path. */
  codeLines: {} as Record<string, number[]>,
  /** Expressions watched permanently. */
  watches: [] as string[],
  app: "",
});

const key = (app: string, path: string) => `nwasabi.source.${app}.${path}`;

/** Reads the loaded application's debug information again. */
export async function refreshDebugInfo(emulator: Emulator, app: string): Promise<void> {
  const info = await emulator.quiet({ cmd: "debug_info" });
  source.app = app;
  source.available = info.ok && info.available === true;
  source.files = source.available ? ((info.files as SourceFile[]) ?? []) : [];
  source.texts = {};
  source.codeLines = {};
  source.frame = 0;
  source.current = source.files[0]?.path ?? null;
  for (const file of source.files) {
    const stored = await idbGet<string>(key(app, file.path));
    if (typeof stored === "string") source.texts[file.path] = stored;
    // The local server (`--src` option) gives the text of the sources: the most up to date, it replaces the one we had kept.
    const served = await fetchServedSource(file.path);
    if (served !== null) source.texts[file.path] = served;
    const lines = await emulator.quiet({ cmd: "source_lines", file_id: file.id });
    if (lines.ok) source.codeLines[file.path] = lines.lines as number[];
  }
  // The file that defines `main`, if known, is a better start than the first one found.
  const main = await emulator.quiet({ cmd: "break_function", name: "main" });
  if (main.ok && typeof main.path === "string") {
    await emulator.quiet({ cmd: "unbreak", address: main.address });
    if (source.files.some((f) => f.path === main.path)) source.current = main.path as string;
  }
}

/** The text of a source file, if the Nwasabi server was started with `--src`; `null` otherwise (other server, unknown file). */
async function fetchServedSource(path: string): Promise<string | null> {
  try {
    const reply = await fetch(`__nwasabi/source?name=${encodeURIComponent(path)}`, { cache: "no-store" });
    return reply.ok && (reply.headers.get("content-type") ?? "").startsWith("text/plain") ? await reply.text() : null;
  } catch {
    return null;
  }
}

/** Reads the server's sources again (after a recompilation, for example); returns the number of files updated. */
export async function reloadServedSources(): Promise<number> {
  let n = 0;
  for (const file of source.files) {
    const text = await fetchServedSource(file.path);
    if (text !== null && text !== source.texts[file.path]) {
      source.texts[file.path] = text;
      n++;
    }
  }
  return n;
}

const basename = (path: string) => path.replace(/\\/g, "/").split("/").pop() ?? path;

/** Matches files given by the user to the DWARF paths (by file name, or by relative path if there is one). */
export async function addSourceFiles(files: File[]): Promise<number> {
  let matched = 0;
  for (const file of files) {
    const text = await file.text();
    const relative = (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name;
    const candidates = source.files.filter((f) => basename(f.path) === file.name);
    if (!candidates.length) continue;
    // Several files with the same name: the one whose path ends like the relative path.
    const best =
      candidates.find((c) => c.path.replace(/\\/g, "/").endsWith(relative.replace(/\\/g, "/"))) ??
      candidates.find((c) => source.texts[c.path] === undefined) ??
      candidates[0];
    if (!best) continue;
    source.texts[best.path] = text;
    await idbSet(key(source.app, best.path), text);
    matched++;
  }
  return matched;
}

export const sourceLines = (path: string | null): string[] | null => {
  if (!path) return null;
  const text = source.texts[path];
  return text === undefined ? null : text.replace(/\r\n?/g, "\n").split("\n");
};

/** The values visible at a frame: parameters, local variables. */
export async function readLocals(emulator: Emulator, frame: number): Promise<{ params: VarValue[]; locals: VarValue[] }> {
  const reply = await emulator.quiet({ cmd: "locals", frame });
  if (!reply.ok) return { params: [], locals: [] };
  return { params: (reply.params as VarValue[]) ?? [], locals: (reply.locals as VarValue[]) ?? [] };
}

export async function evaluateExpression(emulator: Emulator, expr: string, frame: number): Promise<VarValue & { error?: string }> {
  const reply = await emulator.quiet({ cmd: "eval", expr, frame });
  if (!reply.ok) return { type: "", value: "", size: 0, error: String(reply.error) };
  return reply as unknown as VarValue;
}
