// The GIF recorder: header, dimensions, merged frames (two identical frames in a row make only one, longer) and durations.
import { describe, expect, it } from "vitest";
import { GifRecorder } from "../src/gif.js";

const frame = (colors: number[][]) => Uint8ClampedArray.from(colors.flatMap((c) => [...c, 255]));
const red = [255, 0, 0];
const blue = [0, 0, 255];
const white = [255, 255, 255];

/** The durations (in hundredths of a second) of the frames, read from the control extensions (0x21 0xf9). */
function delays(gif: Uint8Array): number[] {
  const out: number[] = [];
  for (let i = 0; i < gif.length - 6; i++) if (gif[i] === 0x21 && gif[i + 1] === 0xf9 && gif[i + 2] === 4) out.push((gif[i + 4] as number) | ((gif[i + 5] as number) << 8));
  return out;
}

describe("GIF recorder", () => {
  const w = 4;
  const h = 2;
  const recorder = new GifRecorder(w, h, 40);
  recorder.add(frame([red, red, white, white, blue, blue, white, white]), 0);
  recorder.add(frame([red, red, white, white, blue, blue, white, white]), 40); // identical: duration extended
  recorder.add(frame([blue, blue, white, white, red, red, white, white]), 120); // different
  const gif = recorder.finish();

  it("writes a GIF89a with the screen's dimensions", () => {
    expect(new TextDecoder().decode(gif.slice(0, 6))).toBe("GIF89a");
    expect((gif[6] as number) | ((gif[7] as number) << 8)).toBe(w);
    expect((gif[8] as number) | ((gif[9] as number) << 8)).toBe(h);
    expect(gif[gif.length - 1]).toBe(0x3b);
  });
  it("merges the repeated frame and counts the durations", () => {
    expect(delays(gif)).toEqual([12, 4]); // 120 ms (two merged frames) then 40 ms
  });
  it("keeps as many frames as there are distinct frames", () => {
    expect(recorder.frames).toBe(3);
  });
});
