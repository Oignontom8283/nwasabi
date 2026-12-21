import { describe, expect, it } from "vitest";
import { searchCommands } from "../src/paletteSearch.js";

const commands = ["Load an application…", "Pause", "Resume", "Restart the application", "Record a GIF", "Open the panel", "Charger une applicâtion"].map((label) => ({ label }));
const labels = (q: string) => searchCommands(commands, q).map((c) => c.label);

describe("palette search", () => {
  it("an empty field keeps everything, in order", () => expect(labels("")).toEqual(commands.map((c) => c.label)));
  it("finds by letters of the name, ignoring case and accents", () => {
    expect(labels("GIF")).toEqual(["Record a GIF"]);
    expect(labels("applicat")).toContain("Charger une applicâtion");
  });
  it("ranks the best match first", () => expect(labels("pan")[0]).toBe("Open the panel"));
  it("keeps nothing when nothing matches", () => expect(labels("zzz")).toEqual([]));
});
