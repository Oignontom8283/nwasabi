// From the computer keyboard and touch gestures to the calculator keys, according to a `KeyMap`.
//
// Several inputs can target the same calculator key (two computer keys, a gesture):
// it stays pressed as long as at least one of them is held.

import { GestureRecognizer, systemClock } from "./gestures.js";
import type { Clock, GesturePhase } from "./gestures.js";
import type { KeyName } from "./keys.js";
import { KeyMap } from "./keymap.js";
import type { GestureName } from "./keymap.js";

/** What we drive: the player (`Player`). */
export interface KeySink {
  key(name: KeyName, down: boolean): void;
}

/** The useful fields of a `KeyboardEvent`. */
export interface HostKeyEvent {
  code: string;
  key: string;
}

/** The useful fields of a `PointerEvent`. */
export interface HostPointerEvent {
  pointerId: number;
  clientX: number;
  clientY: number;
  /** "touch", "pen" or "mouse": a mouse click is neither a tap nor a long press (clicking the screen is how it gets focus). */
  pointerType?: string;
}

/** What is needed from an element or a window to attach events to it. */
export interface EventSource {
  addEventListener(type: string, listener: (event: any) => void): void;
  removeEventListener(type: string, listener: (event: any) => void): void;
}

export class InputMapper {
  private map: KeyMap;
  private readonly recognizer: GestureRecognizer;
  private readonly counts = new Map<KeyName, number>();
  /** Pressed computer keys, mapped to the calculator keys they hold (with the key mapping at that time). */
  private readonly held = new Map<string, readonly KeyName[]>();
  private readonly gestureHeld = new Map<GestureName, readonly KeyName[]>();
  /** The type of each pointer in contact, and whether the current gesture started with the mouse. */
  private readonly pointerKinds = new Map<number, string>();
  private mouseGesture = false;

  constructor(
    private readonly sink: KeySink,
    map: KeyMap = KeyMap.default(),
    private readonly clock: Clock = systemClock,
  ) {
    this.map = map;
    this.recognizer = new GestureRecognizer(
      map.rules,
      map.settings,
      (gesture, fingers, phase) => this.onGesture(gesture, fingers, phase),
      clock,
    );
  }

  get keymap(): KeyMap {
    return this.map;
  }

  /** Changes the key mapping; whatever was held is released. */
  setKeyMap(map: KeyMap): void {
    this.releaseAll();
    this.map = map;
    this.recognizer.configure(map.rules, map.settings);
  }

  /** Releases everything the inputs are holding. */
  releaseAll(): void {
    this.recognizer.cancel();
    for (const keys of [...this.held.values(), ...this.gestureHeld.values()]) this.releaseKeys(keys);
    this.held.clear();
    this.gestureHeld.clear();
  }

  private pressKeys(keys: readonly KeyName[]): void {
    for (const key of keys) {
      const count = this.counts.get(key) ?? 0;
      this.counts.set(key, count + 1);
      if (count === 0) this.sink.key(key, true);
    }
  }

  private releaseKeys(keys: readonly KeyName[]): void {
    for (const key of keys) {
      const count = (this.counts.get(key) ?? 0) - 1;
      if (count > 0) {
        this.counts.set(key, count);
      } else {
        this.counts.delete(key);
        this.sink.key(key, false);
      }
    }
  }

  /**
   * A computer key is pressed (`down`) or released. Returns `true` if the key mapping knows it
   * (the caller can then prevent the browser's default behavior).
   */
  hostKey(event: HostKeyEvent, down: boolean): boolean {
    const id = event.code || `key:${event.key}`;
    if (down) {
      if (this.held.has(id)) return true; // key auto-repeat
      const keys = this.map.resolve(event.code, event.key);
      if (!keys) return false;
      this.held.set(id, keys);
      this.pressKeys(keys);
      return true;
    }
    const keys = this.held.get(id);
    if (!keys) return false;
    this.held.delete(id);
    this.releaseKeys(keys);
    return true;
  }

  /** Pointer events (finger, pen, mouse) on the screen, for gestures. */
  pointerDown(event: HostPointerEvent): void {
    if (this.pointerKinds.size === 0) this.mouseGesture = event.pointerType === "mouse";
    this.pointerKinds.set(event.pointerId, event.pointerType ?? "");
    this.recognizer.down(event.pointerId, event.clientX, event.clientY);
  }

  pointerMove(event: HostPointerEvent): void {
    this.recognizer.move(event.pointerId, event.clientX, event.clientY);
  }

  pointerUp(event: HostPointerEvent): void {
    this.pointerKinds.delete(event.pointerId);
    this.recognizer.up(event.pointerId, event.clientX, event.clientY);
  }

  pointerCancel(): void {
    this.pointerKinds.clear();
    this.recognizer.cancel();
  }

  private onGesture(gesture: GestureName, fingers: number, phase: GesturePhase): void {
    // With the mouse, only drawn gestures (swipe, U-turn) count: a plain click must not press anything.
    if (this.mouseGesture && (gesture === "tap" || gesture === "double_tap" || gesture === "long_press")) return;
    const rule = this.map.rules.find((r) => r.gesture === gesture && r.fingers === fingers);
    if (!rule) return;
    if (phase === "end") {
      const keys = this.gestureHeld.get(gesture);
      if (keys) this.releaseKeys(keys);
      this.gestureHeld.delete(gesture);
      return;
    }
    this.pressKeys(rule.keys);
    if (phase === "start") {
      this.gestureHeld.set(gesture, rule.keys);
    } else {
      this.clock.setTimeout(() => this.releaseKeys(rule.keys), this.map.settings.pressMs);
    }
  }

  /**
   * Attaches the computer keyboard to `target` (often `window`). `ignore` filters out events
   * (for example those of an input field). Returns the function that detaches.
   */
  attachKeyboard(target: EventSource, ignore?: (event: KeyboardEvent) => boolean): () => void {
    const handler = (down: boolean) => (event: KeyboardEvent) => {
      if (ignore?.(event)) return;
      if (this.hostKey(event, down)) event.preventDefault();
    };
    const keydown = handler(true);
    const keyup = handler(false);
    target.addEventListener("keydown", keydown);
    target.addEventListener("keyup", keyup);
    return () => {
      target.removeEventListener("keydown", keydown);
      target.removeEventListener("keyup", keyup);
    };
  }

  /**
   * Attaches touch gestures to `target` (often the screen). For the browser not to scroll
   * the page during a swipe, the element must have `touch-action: none`. Returns the function that detaches.
   */
  attachPointer(target: EventSource): () => void {
    const down = (e: PointerEvent) => {
      (e.currentTarget as Element | null)?.setPointerCapture?.(e.pointerId);
      this.pointerDown(e);
    };
    const move = (e: PointerEvent) => this.pointerMove(e);
    const up = (e: PointerEvent) => this.pointerUp(e);
    const cancel = () => this.pointerCancel();
    target.addEventListener("pointerdown", down);
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
    target.addEventListener("pointercancel", cancel);
    return () => {
      target.removeEventListener("pointerdown", down);
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
      target.removeEventListener("pointercancel", cancel);
    };
  }
}
