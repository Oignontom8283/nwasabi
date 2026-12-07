// Ce que la page charge toute seule au démarrage : `?nwa=`, `?data=`, `?flash=`, `?nmk=`, `?nfs=`, `?nds=` ; `?model=` pour le modèle émulé et `?firmware=` pour la disposition du firmware.
// Les adresses sont relatives à la page ou absolues ; un autre site doit autoriser la lecture (CORS).
// Chaque valeur peut aussi être le contenu lui-même : les octets en base64 derrière `base64:`, ou, pour les formats en
// JSON (`?nmk=`, `?nfs=`, `?flash=`, `?nds=`), le document écrit tel quel (il commence par `{`). `link:` devant une
// adresse est accepté et ne change rien.
// Dans un document JSON, un contenu binaire peut être un lien `"link:…"` : il est suivi avant de donner le document au cœur.

import { fromBase64, toBase64 } from "@nwasabi/js";

export const FILE_PARAMS = ["nwa", "data", "flash", "nmk", "nfs", "nds"] as const;
export type FileParam = (typeof FILE_PARAMS)[number];

/** Les adresses données dans l'URL de la page (`null` si absentes). */
export function launchParams(search = location.search): Record<FileParam, string | null> {
  const params = new URLSearchParams(search);
  return Object.fromEntries(FILE_PARAMS.map((name) => [name, params.get(name)])) as Record<FileParam, string | null>;
}

/** Le modèle demandé par `?model=` (`n0110`, `n0115` ou `n0120`), s'il est valide. */
export function launchModel(search = location.search): "n0110" | "n0115" | "n0120" | null {
  const value = new URLSearchParams(search).get("model")?.toLowerCase();
  return value === "n0110" || value === "n0115" || value === "n0120" ? value : null;
}

/** La disposition du firmware demandée par `?firmware=` (`24` ou `26.4.0`), si elle est valide. */
export function launchFirmware(search = location.search): "24" | "26.4.0" | null {
  const value = new URLSearchParams(search).get("firmware");
  return value === "24" || value === "26.4.0" ? value : null;
}

/** Vrai si la valeur est un document JSON écrit dans l'URL plutôt qu'une adresse : elle commence par `{` (aucune adresse ne le fait). */
export function isInlineJson(value: string): boolean {
  return value.trimStart().startsWith("{");
}

/** Le préfixe des octets écrits en base64 (`base64:f0VMRg…`). */
const BASE64 = "base64:";
/** Le préfixe d'un lien (`link:jeu.nwa`). */
const LINK = "link:";

/** Vrai si la valeur porte son contenu (octets en base64 ou document JSON) plutôt qu'une adresse. */
const isInline = (value: string): boolean => value.startsWith(BASE64) || isInlineJson(value);

/** L'adresse d'une valeur, sans le préfixe `link:` s'il est là. */
const addressOf = (value: string): string => (value.startsWith(LINK) ? value.slice(LINK.length) : value);

/** Les octets écrits derrière `base64:`. L'alphabet « URL » (`-`, `_`) est accepté, le `=` final est facultatif. Un `+`
 * non encodé devient une espace en passant par l'URL : base64 n'a pas d'espace, donc chacune est un `+` à rendre. */
function inlineBytes(name: FileParam, value: string): Uint8Array {
  const text = value.slice(BASE64.length).replace(/ /g, "+").replace(/-/g, "+").replace(/_/g, "/");
  try {
    return fromBase64(text);
  } catch {
    throw new Base64Error(name);
  }
}

/** Le texte d'un paramètre JSON : le document écrit tel quel, ses octets en base64 (UTF-8), ou le fichier téléchargé. */
export async function launchText(name: FileParam, value: string): Promise<string> {
  if (isInlineJson(value)) return value;
  if (value.startsWith(BASE64)) return new TextDecoder().decode(inlineBytes(name, value));
  return (await fetchFile(addressOf(value))).text();
}

/** Les octets d'un paramètre binaire : écrits en base64 derrière `base64:`, sinon le fichier téléchargé à cette adresse. */
export async function launchBytes(name: FileParam, value: string): Promise<Uint8Array> {
  if (value.startsWith(BASE64)) return inlineBytes(name, value);
  return new Uint8Array(await (await fetchFile(addressOf(value))).arrayBuffer());
}

/** Le nom à citer dans un message d'erreur : l'adresse, ou le paramètre (`?nmk=`) pour un contenu écrit dans l'URL. */
export function sourceOf(name: FileParam, value: string): string {
  return isInline(value) ? `?${name}=` : addressOf(value);
}

/** Le nom de fichier d'un paramètre binaire : celui de l'adresse, ou `fallback` pour des octets écrits dans l'URL. */
export function bytesName(value: string, fallback: string): string {
  return isInline(value) ? fallback : fileNameOf(addressOf(value));
}

/** L'adresse contre laquelle les liens d'un document se lisent : celle du fichier, ou la page pour un document écrit dans l'URL. */
export function baseOf(value: string): string {
  return isInline(value) ? location.href : new URL(addressOf(value), location.href).href;
}

/** L'adresse d'un lien : un texte qui commence par `link:`. */
function linkOf(value: unknown): string | null {
  return typeof value === "string" && value.startsWith(LINK) ? value.slice(LINK.length) : null;
}

/** Remplace chaque lien `"link:…"` du document par les octets téléchargés, en base64 ; les adresses relatives se
 * lisent contre `base`. Les téléchargements se font en même temps. */
export async function resolveLinks(document: unknown, base: string = location.href): Promise<unknown> {
  const url = linkOf(document);
  if (url !== null) {
    const reply = await fetchFile(new URL(url, base).href);
    return toBase64(new Uint8Array(await reply.arrayBuffer()));
  }
  if (Array.isArray(document)) return Promise.all(document.map((item) => resolveLinks(item, base)));
  if (typeof document === "object" && document !== null) {
    const entries = await Promise.all(Object.entries(document).map(async ([key, item]) => [key, await resolveLinks(item, base)]));
    return Object.fromEntries(entries);
  }
  return document;
}

/** Octets en base64 illisibles dans l'URL : `param` dit lequel des paramètres. */
export class Base64Error extends Error {
  param: FileParam;
  constructor(param: FileParam) {
    super(`?${param}= : base64`);
    this.param = param;
  }
}

/** Erreur de téléchargement : `url` dit laquelle des adresses a échoué. */
export class FetchError extends Error {
  url: string;
  reason: string;
  constructor(url: string, reason: string) {
    super(`${url} : ${reason}`);
    this.url = url;
    this.reason = reason;
  }
}

/** Télécharge un fichier. */
export async function fetchFile(url: string): Promise<Response> {
  let reply: Response;
  try {
    reply = await fetch(url, { mode: "cors" });
  } catch {
    throw new FetchError(url, "network");
  }
  if (!reply.ok) throw new FetchError(url, `http:${reply.status}`);
  return reply;
}

/** Le nom de fichier d'une adresse (`https://x.org/a/jeu.nwa?v=2` → `jeu.nwa`). */
export function fileNameOf(url: string): string {
  const path = new URL(url, location.href).pathname;
  return decodeURIComponent(path.slice(path.lastIndexOf("/") + 1)) || "application.nwa";
}
