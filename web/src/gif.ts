// Recording the screen as an animated GIF: the 256-color palette is chosen from the first frame (a calculator screen has few
// colors) and the compression is done by `gifenc`. A frame identical to the previous one is not repeated: the duration
// of the previous one is extended.

import { applyPalette, GIFEncoder, quantize } from "gifenc";
import type { Encoder, Palette } from "gifenc";

const MAX_COLORS = 256;
/** Minimum duration of a frame, in milliseconds (a GIF counts in hundredths of a second). */
const MIN_DELAY = 20;

export class GifRecorder {
  private readonly encoder: Encoder = GIFEncoder();
  private palette: Palette | null = null;
  private pending: { indices: Uint8Array; delay: number } | null = null;
  private lastAt = 0;
  frames = 0;

  constructor(
    private readonly width: number,
    private readonly height: number,
    /** Minimum duration between two kept frames, in milliseconds (the GIF is lighter than at 60 frames per second). */
    private readonly interval = 40,
  ) {}

  /** Adds a frame (RGBA, `width × height`), seen at time `now` (milliseconds). Frames too close together are ignored. */
  add(rgba: Uint8ClampedArray, now: number): void {
    if (this.frames > 0 && now - this.lastAt < this.interval) return;
    if (!this.palette) this.palette = quantize(rgba, MAX_COLORS);
    const indices = applyPalette(rgba, this.palette);
    const elapsed = this.frames === 0 ? this.interval : now - this.lastAt;
    this.lastAt = now;
    this.frames++;
    if (this.pending) {
      const same = this.pending.indices.every((v, i) => v === indices[i]);
      if (same) {
        this.pending.delay += elapsed;
        return;
      }
      this.flush(elapsed);
    }
    this.pending = { indices, delay: 0 };
  }

  /** Writes the pending frame, with the time it stayed on screen. */
  private flush(extraDelay: number): void {
    const frame = this.pending;
    if (!frame || !this.palette) return;
    const delay = Math.max(MIN_DELAY, frame.delay + extraDelay);
    // The first frame carries the (global) palette and the infinite loop; the following ones use it.
    const first = this.encoder.bytes().length === 0;
    this.encoder.writeFrame(frame.indices, this.width, this.height, first ? { palette: this.palette, delay, repeat: 0 } : { delay });
    this.pending = null;
  }

  /** Ends the recording and returns the GIF file. */
  finish(): Uint8Array {
    if (this.pending) this.flush(this.interval);
    this.encoder.finish();
    return this.encoder.bytes();
  }
}
