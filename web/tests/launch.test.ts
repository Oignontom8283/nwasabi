import { afterEach, describe, expect, it, vi } from "vitest";
import { Base64Error, baseOf, bytesName, FILE_PARAMS, isInlineJson, launchBytes, launchFirmware, launchModel, launchParams, launchText, resolveLinks, sourceOf } from "../src/launch.js";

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
    expect(await launchText("nmk", nmk as string)).toBe(doc);
    expect(fetch).not.toHaveBeenCalled();
    expect(sourceOf("nmk", doc)).toBe("?nmk=");
  });

  it("télécharge une adresse", async () => {
    const fetch = vi.fn(async () => new Response('{"nfs":1}'));
    vi.stubGlobal("fetch", fetch);
    expect(await launchText("nfs", "fichiers.nfs")).toBe('{"nfs":1}');
    expect(fetch).toHaveBeenCalledWith("fichiers.nfs", { mode: "cors" });
    expect(sourceOf("nfs", "fichiers.nfs")).toBe("fichiers.nfs");
  });
});

describe("octets en base64 dans l'URL", () => {
  it("décode base64 et base64url, avec ou sans =, et un + devenu espace", async () => {
    const bytes = Uint8Array.from([0xfb, 0xff, 0x7f, 0x01]);
    const standard = btoa(String.fromCharCode(...bytes)); // "+/9/AQ=="
    for (const text of [standard, standard.replace(/=+$/, ""), standard.replace(/\+/g, "-").replace(/\//g, "_"), standard.replace(/\+/g, " ")]) {
      expect([...(await launchBytes("nwa", `base64:${text}`))]).toEqual([...bytes]);
    }
    const { nwa } = launchParams(`?nwa=base64:${standard}`); // le + non encodé arrive en espace
    expect([...(await launchBytes("nwa", nwa as string))]).toEqual([...bytes]);
  });

  it("refuse du base64 illisible en nommant le paramètre", async () => {
    await expect(launchBytes("data", "base64:a")).rejects.toBeInstanceOf(Base64Error);
    await expect(launchBytes("data", "base64:a")).rejects.toMatchObject({ param: "data" });
  });

  it("télécharge une adresse et garde son nom", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(new Uint8Array([1, 2]))));
    expect([...(await launchBytes("nwa", "jeu.nwa"))]).toEqual([1, 2]);
    expect(bytesName("jeu.nwa", "application.nwa")).toBe("jeu.nwa");
    expect(bytesName("base64:AQI", "application.nwa")).toBe("application.nwa");
  });
});

describe("préfixes link: et base64: sur tous les paramètres", () => {
  it("link: devant une adresse ne change rien", async () => {
    const fetch = vi.fn(async () => new Response('{"nmk":1}'));
    vi.stubGlobal("fetch", fetch);
    expect(await launchText("nmk", "link:jeu.nmk")).toBe('{"nmk":1}');
    expect(fetch).toHaveBeenCalledWith("jeu.nmk", { mode: "cors" });
    expect(sourceOf("nmk", "link:jeu.nmk")).toBe("jeu.nmk");
    expect(bytesName("link:https://x.org/a/jeu.nwa", "application.nwa")).toBe("jeu.nwa");
    expect(baseOf("link:https://x.org/a/etat.nds")).toBe("https://x.org/a/etat.nds");
  });

  it("un document JSON peut être donné en base64 (UTF-8)", async () => {
    vi.stubGlobal("fetch", vi.fn());
    const doc = '{"nmk":1,"name":"Défaut"}';
    const b64 = btoa(String.fromCharCode(...new TextEncoder().encode(doc)));
    expect(await launchText("nmk", `base64:${b64}`)).toBe(doc);
    expect(sourceOf("nmk", `base64:${b64}`)).toBe("?nmk=");
    expect(baseOf(`base64:${b64}`)).toBe(location.href);
  });
});

describe("liens dans les documents JSON", () => {
  it("remplace chaque link: par les octets en base64, adresses relatives au document", async () => {
    const fetch = vi.fn(async (url: string) => new Response(new TextEncoder().encode(url.endsWith("a.py") ? "A" : "B")));
    vi.stubGlobal("fetch", fetch);
    const doc = { nfs: 1, files: [{ name: "a.py", content: "link:a.py" }, { name: "b.py", content: "link:/x/b.py" }, { name: "c.py", content: "Qw==" }] };
    const resolved = (await resolveLinks(doc, "https://exemple.org/dossier/fichiers.nfs")) as typeof doc;
    expect(resolved.files.map((f) => f.content)).toEqual([btoa("A"), btoa("B"), "Qw=="]);
    expect(fetch.mock.calls.map((c) => c[0]).sort()).toEqual(["https://exemple.org/dossier/a.py", "https://exemple.org/x/b.py"]);
  });

  it("ne prend pas pour un lien un texte sans le préfixe, ni un objet", async () => {
    vi.stubGlobal("fetch", vi.fn());
    const doc = { app: { nwa: "base64:AQID", data: "AQID", name: "Jeu", other: { url: "jeu.nwa" } } };
    expect(await resolveLinks(doc)).toEqual(doc);
  });

  it("une adresse de document sert de base, un document écrit dans l'URL prend la page", () => {
    expect(baseOf("https://exemple.org/a/etat.nds")).toBe("https://exemple.org/a/etat.nds");
    expect(baseOf('{"nds":1}')).toBe(location.href);
  });
});

// Repris de l'ancien script tests/web/launch.mjs.
describe("paramètres de l'adresse", () => {
  it("nomme les fichiers à charger", () => {
    expect([...FILE_PARAMS].sort()).toEqual(["data", "flash", "nds", "nfs", "nmk", "nwa"]);
    const params = launchParams("?nwa=https://x.org/a.nwa&flash=k.nfd&nds=s.nds&lang=en");
    expect(params.nwa).toBe("https://x.org/a.nwa");
    expect(params.flash).toBe("k.nfd");
    expect(params.nds).toBe("s.nds");
    expect(params.data).toBeNull();
  });

  it("lit le modèle, sans tenir compte de la casse, et ignore un modèle inconnu", () => {
    expect(launchModel("?model=n0120")).toBe("n0120");
    expect(launchModel("?model=N0115")).toBe("n0115");
    expect(launchModel("?model=n9999")).toBeNull();
    expect(launchModel("?nwa=a.nwa")).toBeNull();
  });

  it("lit la disposition du firmware", () => {
    expect(launchFirmware("?firmware=24")).toBe("24");
    expect(launchFirmware("?firmware=26.4.0")).toBe("26.4.0");
    expect(launchFirmware("?firmware=25")).toBeNull();
    expect(launchFirmware("")).toBeNull();
  });
});
