// The keyboard shortcuts: each combination gives the expected command, modifiers are exact and the key position takes precedence
// over the character (an AZERTY keyboard gives the same shortcuts as a QWERTY one).
import { describe, expect, it } from "vitest";
import { shortcutOf } from "../src/shortcuts.js";

const press = (init: KeyboardEventInit) => shortcutOf(new KeyboardEvent("keydown", init));

describe("shortcuts", () => {
  it("Ctrl or Cmd + key", () => {
    expect(press({ code: "Space", key: " ", ctrlKey: true })).toBe("toggleRun");
    expect(press({ code: "Space", key: " ", metaKey: true })).toBe("toggleRun");
    expect(press({ code: "Space", key: " ", ctrlKey: true, shiftKey: true })).toBe("restart");
    expect(press({ code: "Period", key: ".", ctrlKey: true })).toBe("frame");
    expect(press({ code: "KeyE", key: "e", ctrlKey: true })).toBe("capture");
    expect(press({ code: "KeyE", key: "E", ctrlKey: true, shiftKey: true })).toBe("copy");
    expect(press({ code: "KeyG", key: "g", ctrlKey: true })).toBe("gif");
    expect(press({ code: "KeyG", key: "G", ctrlKey: true, shiftKey: true })).toBe("video");
    expect(press({ code: "Enter", key: "Enter", ctrlKey: true })).toBe("fullscreen");
    expect(press({ code: "KeyB", key: "b", ctrlKey: true })).toBe("large");
    expect(press({ code: "KeyJ", key: "j", ctrlKey: true })).toBe("panel");
    expect(press({ code: "KeyS", key: "s", ctrlKey: true })).toBe("quickSave");
    expect(press({ code: "KeyO", key: "o", ctrlKey: true })).toBe("quickLoad");
    expect(press({ code: "KeyR", key: "r", ctrlKey: true })).toBe("reload");
  });
  it("the old combinations with Alt", () => {
    expect(press({ code: "KeyP", key: "p", altKey: true })).toBe("toggleRun");
    expect(press({ code: "KeyR", key: "r", altKey: true, shiftKey: true })).toBe("restart");
    expect(press({ code: "KeyG", key: "G", altKey: true, shiftKey: true })).toBe("video");
    expect(press({ code: "KeyT", key: "t", altKey: true })).toBe("panel");
  });
  it("the modifiers are exact", () => {
    expect(press({ code: "KeyS", key: "S", ctrlKey: true, shiftKey: true })).toBeNull();
    expect(press({ code: "KeyS", key: "s", ctrlKey: true, altKey: true })).toBeNull();
    expect(press({ code: "KeyS", key: "s" })).toBeNull();
    expect(press({ code: "KeyZ", key: "z", ctrlKey: true })).toBeNull();
  });
  it("the key position takes precedence over the character (AZERTY)", () => {
    expect(press({ code: "KeyE", key: "é", ctrlKey: true })).toBe("capture");
  });
});
