import { afterEach, describe, expect, it, vi } from "vitest";
import { Base64Error, baseOf, bytesName, FILE_PARAMS, isInlineJson, launchBytes, launchFirmware, launchModel, launchParams, launchText, resolveLinks, sourceOf } from "../src/launch.js";

afterEach(() => vi.unstubAllGlobals());

describe("JSON parameters written in the URL", () => {
  it("recognizes a JSON document, not an address", () => {
    expect(isInlineJson('{"nmk":1}')).toBe(true);
    expect(isInlineJson('  {"nmk":1}')).toBe(true);
    expect(isInlineJson("game.nmk")).toBe(false);
    expect(isInlineJson("https://example.org/game.nmk")).toBe(false);
  });

  it("reads the document decoded from the URL without downloading anything", async () => {
    const fetch = vi.fn();
    vi.stubGlobal("fetch", fetch);
    const doc = '{"nmk":1,"keyboard":{"Space":"ok"},"name":"a&b #1 + 2"}';
    const { nmk } = launchParams(`?nwa=game.nwa&nmk=${encodeURIComponent(doc)}`);
    expect(nmk).toBe(doc);
    expect(await launchText("nmk", nmk as string)).toBe(doc);
    expect(fetch).not.toHaveBeenCalled();
    expect(sourceOf("nmk", doc)).toBe("?nmk=");
  });

  it("downloads an address", async () => {
    const fetch = vi.fn(async () => new Response('{"nfs":1}'));
    vi.stubGlobal("fetch", fetch);
    expect(await launchText("nfs", "files.nfs")).toBe('{"nfs":1}');
    expect(fetch).toHaveBeenCalledWith("files.nfs", { mode: "cors" });
    expect(sourceOf("nfs", "files.nfs")).toBe("files.nfs");
  });
});

describe("octets en base64 dans l'URL", () => {
  it("decodes base64 and base64url, with or without =, and a + turned into a space", async () => {
    const bytes = Uint8Array.from([0xfb, 0xff, 0x7f, 0x01]);
    const standard = btoa(String.fromCharCode(...bytes)); // "+/9/AQ=="
    for (const text of [standard, standard.replace(/=+$/, ""), standard.replace(/\+/g, "-").replace(/\//g, "_"), standard.replace(/\+/g, " ")]) {
      expect([...(await launchBytes("nwa", `base64:${text}`))]).toEqual([...bytes]);
    }
    const { nwa } = launchParams(`?nwa=base64:${standard}`); // the unencoded + arrives as a space
    expect([...(await launchBytes("nwa", nwa as string))]).toEqual([...bytes]);
  });

  it("rejects unreadable base64, naming the parameter", async () => {
    await expect(launchBytes("data", "base64:a")).rejects.toBeInstanceOf(Base64Error);
    await expect(launchBytes("data", "base64:a")).rejects.toMatchObject({ param: "data" });
  });

  it("downloads an address and keeps its name", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response(new Uint8Array([1, 2]))));
    expect([...(await launchBytes("nwa", "game.nwa"))]).toEqual([1, 2]);
    expect(bytesName("game.nwa", "application.nwa")).toBe("game.nwa");
    expect(bytesName("base64:AQI", "application.nwa")).toBe("application.nwa");
  });
});

describe("link: and base64: prefixes on all the parameters", () => {
  it("link: devant une adresse ne change rien", async () => {
    const fetch = vi.fn(async () => new Response('{"nmk":1}'));
    vi.stubGlobal("fetch", fetch);
    expect(await launchText("nmk", "link:game.nmk")).toBe('{"nmk":1}');
    expect(fetch).toHaveBeenCalledWith("game.nmk", { mode: "cors" });
    expect(sourceOf("nmk", "link:game.nmk")).toBe("game.nmk");
    expect(bytesName("link:https://x.org/a/game.nwa", "application.nwa")).toBe("game.nwa");
    expect(baseOf("link:https://x.org/a/state.nds")).toBe("https://x.org/a/state.nds");
  });

  it("a JSON document can be given in base64 (UTF-8)", async () => {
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
    const resolved = (await resolveLinks(doc, "https://example.org/folder/files.nfs")) as typeof doc;
    expect(resolved.files.map((f) => f.content)).toEqual([btoa("A"), btoa("B"), "Qw=="]);
    expect(fetch.mock.calls.map((c) => c[0]).sort()).toEqual(["https://example.org/folder/a.py", "https://example.org/x/b.py"]);
  });

  it("does not take for a link a text without the prefix, nor an object", async () => {
    vi.stubGlobal("fetch", vi.fn());
    const doc = { app: { nwa: "base64:AQID", data: "AQID", name: "Game", other: { url: "game.nwa" } } };
    expect(await resolveLinks(doc)).toEqual(doc);
  });

  it("a document's address serves as base, a document written in the URL takes the page", () => {
    expect(baseOf("https://example.org/a/state.nds")).toBe("https://example.org/a/state.nds");
    expect(baseOf('{"nds":1}')).toBe(location.href);
  });
});

// Taken over from the former script tests/web/launch.mjs.
describe("address parameters", () => {
  it("names the files to load", () => {
    expect([...FILE_PARAMS].sort()).toEqual(["data", "flash", "nds", "nfs", "nmk", "nwa"]);
    const params = launchParams("?nwa=https://x.org/a.nwa&flash=k.nfd&nds=s.nds&lang=en");
    expect(params.nwa).toBe("https://x.org/a.nwa");
    expect(params.flash).toBe("k.nfd");
    expect(params.nds).toBe("s.nds");
    expect(params.data).toBeNull();
  });

  it("reads the model, ignoring case, and ignores an unknown model", () => {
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
