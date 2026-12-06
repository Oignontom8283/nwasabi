import { afterEach, describe, expect, it, vi } from "vitest";
import { isInlineJson, launchParams, launchText, sourceOf } from "../src/launch.js";

afterEach(() => vi.unstubAllGlobals());

describe("paramètres JSON écrits dans l'URL", () => {
  it("reconnaît un document JSON, pas une adresse", () => {
    expect(isInlineJson('{"nmk":1}')).toBe(true);
    expect(isInlineJson('  {"nmk":1}')).toBe(true);
    expect(isInlineJson("jeu.nmk")).toBe(false);
    expect(isInlineJson("https://exemple.org/jeu.nmk")).toBe(false);
  });

  it("lit le document décodé de l'URL sans rien télécharger", async () => {
    const fetch = vi.fn();
    vi.stubGlobal("fetch", fetch);
    const doc = '{"nmk":1,"keyboard":{"Space":"ok"},"name":"a&b #1 + 2"}';
    const { nmk } = launchParams(`?nwa=jeu.nwa&nmk=${encodeURIComponent(doc)}`);
    expect(nmk).toBe(doc);
    expect(await launchText(nmk as string)).toBe(doc);
    expect(fetch).not.toHaveBeenCalled();
    expect(sourceOf("nmk", doc)).toBe("?nmk=");
  });

  it("télécharge une adresse", async () => {
    const fetch = vi.fn(async () => new Response('{"nfs":1}'));
    vi.stubGlobal("fetch", fetch);
    expect(await launchText("fichiers.nfs")).toBe('{"nfs":1}');
    expect(fetch).toHaveBeenCalledWith("fichiers.nfs", { mode: "cors" });
    expect(sourceOf("nfs", "fichiers.nfs")).toBe("fichiers.nfs");
  });
});
