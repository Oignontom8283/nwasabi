// Touch gesture recognition: tap, double tap, long press and swipe, with one, two or three
// fingers. It depends on neither the browser nor the calculator: it receives finger positions (with
// the time) and returns gestures. The link with the keys is made by `InputMapper`.

import type { GestureName, TouchRule, TouchSettings } from "./keymap.js";

/** Timers and time, replaceable for tests. */
export interface Clock {
  /** Time in milliseconds (increasing). */
  now(): number;
  setTimeout(callback: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

export const systemClock: Clock = {
  now: () => (typeof performance !== "undefined" ? performance.now() : Date.now()),
  setTimeout: (callback, ms) => setTimeout(callback, ms),
  clearTimeout: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/**
 * - `instant`: the gesture is over (tap, swipe, long press without "while the finger stays down");
 * - `start` / `end`: a long press whose key stays pressed until the finger is lifted.
 */
export type GesturePhase = "instant" | "start" | "end";

export type GestureHandler = (gesture: GestureName, fingers: number, phase: GesturePhase) => void;

interface Finger {
  x0: number;
  y0: number;
  x: number;
  y: number;
  /** The finger's path, one point every `STEP` pixels at least (to recognize a U-turn). */
  path: Array<[number, number]>;
}

/** Minimum distance between two points of the path: below it, finger tremor would distort the direction. */
const STEP = 10;
/** A U-turn turns by at least this many degrees (180 for a perfect half circle, a bit less by hand) ... */
const UTURN_MIN_DEGREES = 150;
/** ... and by at most this many: beyond that, it is a circle, not a U-turn. */
const UTURN_MAX_DEGREES = 280;
/** The path must be at least this many times as long as a swipe distance. */
const UTURN_MIN_LENGTH = 1.5;
/** A zigzag path (turning sometimes one way, sometimes the other) is not a U-turn. */
const UTURN_STRAIGHTNESS = 1.6;

/** The smallest angle between two directions, signed, in radians (from −π to π). */
const turnBetween = (a: number, b: number): number => {
  let d = b - a;
  while (d > Math.PI) d -= 2 * Math.PI;
  while (d <= -Math.PI) d += 2 * Math.PI;
  return d;
};

/**
 * Is the path a U-turn: a curve that turns by half a circle (from 150° to 280°), always the same way?
 * A quarter circle (90°), a straight line or a zigzag are not.
 */
export function isUTurn(path: ReadonlyArray<readonly [number, number]>, swipeDistance: number): boolean {
  if (path.length < 3) return false;
  let length = 0;
  const headings: number[] = [];
  for (let i = 1; i < path.length; i++) {
    const [x0, y0] = path[i - 1]!;
    const [x1, y1] = path[i]!;
    length += Math.hypot(x1 - x0, y1 - y0);
    headings.push(Math.atan2(y1 - y0, x1 - x0));
  }
  if (length < swipeDistance * UTURN_MIN_LENGTH) return false;
  let signed = 0;
  let total = 0;
  for (let i = 1; i < headings.length; i++) {
    const turn = turnBetween(headings[i - 1]!, headings[i]!);
    signed += turn;
    total += Math.abs(turn);
  }
  const degrees = (Math.abs(signed) * 180) / Math.PI;
  return degrees >= UTURN_MIN_DEGREES && degrees <= UTURN_MAX_DEGREES && total <= Math.abs(signed) * UTURN_STRAIGHTNESS;
}

export class GestureRecognizer {
  private readonly fingers = new Map<number, Finger>();
  // Fingers already lifted during the gesture (for the distance covered).
  private readonly lifted = new Map<number, Finger>();
  private maxFingers = 0;
  private longHandle: unknown = null;
  /** A recognized long press: `fingers` fingers, and whether its end must be reported. */
  private long: { fingers: number; held: boolean } | null = null;
  private lastTap: { fingers: number; time: number } | null = null;
  private tapHandle: unknown = null;

  constructor(
    private rules: readonly TouchRule[],
    private settings: TouchSettings,
    private readonly handler: GestureHandler,
    private readonly clock: Clock = systemClock,
  ) {}

  /** Changes the rules (gestures in progress are abandoned). */
  configure(rules: readonly TouchRule[], settings: TouchSettings): void {
    this.cancel();
    this.rules = rules;
    this.settings = settings;
  }

  private rule(gesture: GestureName, fingers: number): TouchRule | undefined {
    return this.rules.find((r) => r.gesture === gesture && r.fingers === fingers);
  }

  private wants(gesture: GestureName): boolean {
    return this.rules.some((r) => r.gesture === gesture);
  }

  down(id: number, x: number, y: number): void {
    if (this.fingers.size === 0) this.begin();
    this.fingers.set(id, { x0: x, y0: y, x, y, path: [[x, y]] });
    this.maxFingers = Math.max(this.maxFingers, this.fingers.size);
  }

  move(id: number, x: number, y: number): void {
    const finger = this.fingers.get(id);
    if (!finger) return;
    finger.x = x;
    finger.y = y;
    this.extend(finger, x, y);
  }

  /** Adds a point to the path if the finger has moved far enough since the last one. */
  private extend(finger: Finger, x: number, y: number): void {
    const [lastX, lastY] = finger.path[finger.path.length - 1]!;
    if (Math.hypot(x - lastX, y - lastY) >= STEP) finger.path.push([x, y]);
  }

  up(id: number, x?: number, y?: number): void {
    const finger = this.fingers.get(id);
    if (!finger) return;
    if (x !== undefined && y !== undefined) {
      finger.x = x;
      finger.y = y;
      this.extend(finger, x, y);
    }
    // The gesture is judged when the last finger is lifted, using the positions of all fingers.
    if (this.fingers.size > 1) {
      this.lifted.set(id, finger);
      this.fingers.delete(id);
      return;
    }
    this.lifted.set(id, finger);
    this.fingers.delete(id);
    this.finish();
  }

  /** Abandons the current gesture, reporting nothing (except the end of a held long press). */
  cancel(): void {
    this.clearLong();
    if (this.long?.held) this.handler("long_press", this.long.fingers, "end");
    this.long = null;
    this.fingers.clear();
    this.lifted.clear();
    this.maxFingers = 0;
    if (this.tapHandle !== null) this.clock.clearTimeout(this.tapHandle);
    this.tapHandle = null;
    this.lastTap = null;
  }

  private begin(): void {
    this.lifted.clear();
    this.maxFingers = 0;
    this.long = null;
    this.clearLong();
    if (this.wants("long_press")) {
      this.longHandle = this.clock.setTimeout(() => this.onLongPress(), this.settings.longPressMs);
    }
  }

  private clearLong(): void {
    if (this.longHandle !== null) this.clock.clearTimeout(this.longHandle);
    this.longHandle = null;
  }

  /** Average displacement of all the gesture's fingers since they touched down. */
  private displacement(): { dx: number; dy: number } {
    const all = [...this.lifted.values(), ...this.fingers.values()];
    if (all.length === 0) return { dx: 0, dy: 0 };
    const dx = all.reduce((sum, f) => sum + (f.x - f.x0), 0) / all.length;
    const dy = all.reduce((sum, f) => sum + (f.y - f.y0), 0) / all.length;
    return { dx, dy };
  }

  private moved(): boolean {
    const { dx, dy } = this.displacement();
    return Math.hypot(dx, dy) >= this.settings.swipeDistance;
  }

  /** Is the path of the finger that moved the most a U-turn? */
  private uTurn(): boolean {
    const all = [...this.lifted.values(), ...this.fingers.values()];
    return all.some((f) => isUTurn(f.path, this.settings.swipeDistance));
  }

  private onLongPress(): void {
    this.longHandle = null;
    // A finger that has already moved like in a swipe is no longer a press.
    if (this.moved()) return;
    const rule = this.rule("long_press", Math.min(this.maxFingers, 3));
    if (!rule) return;
    this.long = { fingers: rule.fingers, held: rule.whileHeld };
    this.handler("long_press", rule.fingers, rule.whileHeld ? "start" : "instant");
  }

  private finish(): void {
    this.clearLong();
    const fingers = Math.min(this.maxFingers, 3);
    if (this.long) {
      if (this.long.held) this.handler("long_press", this.long.fingers, "end");
      this.long = null;
      return;
    }
    if (this.rule("u_turn", fingers) && this.uTurn()) {
      this.handler("u_turn", fingers, "instant");
      return;
    }
    const { dx, dy } = this.displacement();
    if (Math.hypot(dx, dy) >= this.settings.swipeDistance) {
      const gesture: GestureName =
        Math.abs(dx) >= Math.abs(dy) ? (dx > 0 ? "swipe_right" : "swipe_left") : dy > 0 ? "swipe_down" : "swipe_up";
      if (this.rule(gesture, fingers)) this.handler(gesture, fingers, "instant");
      return;
    }
    this.tap(fingers);
  }

  private tap(fingers: number): void {
    const now = this.clock.now();
    const twice = this.rule("double_tap", fingers);
    if (twice && this.lastTap?.fingers === fingers && now - this.lastTap.time <= this.settings.doubleTapMs) {
      if (this.tapHandle !== null) this.clock.clearTimeout(this.tapHandle);
      this.tapHandle = null;
      this.lastTap = null;
      this.handler("double_tap", fingers, "instant");
      return;
    }
    const once = this.rule("tap", fingers);
    if (!twice) {
      if (once) this.handler("tap", fingers, "instant");
      return;
    }
    // A double tap is possible: the single tap waits to know whether a second one follows.
    this.lastTap = { fingers, time: now };
    if (once) {
      this.tapHandle = this.clock.setTimeout(() => {
        this.tapHandle = null;
        this.lastTap = null;
        this.handler("tap", fingers, "instant");
      }, this.settings.doubleTapMs);
    }
  }
}
