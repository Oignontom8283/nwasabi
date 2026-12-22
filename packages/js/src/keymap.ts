// Mapping of inputs (computer keyboard, touch gestures) to the calculator keys.
// The format (`.nmk` files) is described in `docs/en/reference/formats/nmk.md`; reading mirrors that of the Rust core
// (`src/keymap/`) and both are tested with the same files (`tests/nmk/`).

import { KEYS } from "./keys.js";
import type { KeyName } from "./keys.js";

/** Version of the format this library can read. */
export const NMK_VERSION = 1;

export const GESTURES = [
  "tap",
  "double_tap",
  "long_press",
  "swipe_left",
  "swipe_right",
  "swipe_up",
  "swipe_down",
  "u_turn",
] as const;
export type GestureName = (typeof GESTURES)[number];

/** A touch rule: this gesture, with this number of fingers, presses these keys. */
export interface TouchRule {
  gesture: GestureName;
  fingers: number;
  keys: KeyName[];
  /** Long press only: the key stays pressed as long as the finger stays down. */
  whileHeld: boolean;
}

export interface TouchSettings {
  /** Minimum distance of a swipe, in pixels. */
  swipeDistance: number;
  longPressMs: number;
  doubleTapMs: number;
  /** How long the key stays pressed for a one-shot gesture. */
  pressMs: number;
}

/** Invalid NMK file: `path` locates the error (`keyboard.KeyW`, `touch.rules[1].gesture`). */
export class NmkError extends Error {
  constructor(
    readonly path: string,
    message: string,
  ) {
    super(path ? `${path}: ${message}` : message);
    this.name = "NmkError";
  }
}

type Obj = Record<string, unknown>;
type Chord = KeyName[] | null;
interface RawRule {
  gesture: GestureName;
  fingers: number;
  keys: Chord;
  whileHeld: boolean;
}

const isObject = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const isCount = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

function allowOnly(object: Obj, path: string, allowed: string[]): void {
  for (const field of Object.keys(object)) {
    if (!allowed.includes(field)) {
      throw new NmkError(
        path ? `${path}.${field}` : field,
        `unknown field (expected: ${allowed.join(", ")})`,
      );
    }
  }
}

/** Validates a computer key: `KeyW` (code) or `key:e` (character). */
function checkHostKey(id: string, path: string): void {
  const colon = id.indexOf(":");
  if (colon < 0) {
    if (!/^[A-Za-z0-9]+$/.test(id)) {
      throw new NmkError(path, "a key code is written with letters and digits (KeyW, Digit1...)");
    }
    return;
  }
  const prefix = id.slice(0, colon);
  const value = id.slice(colon + 1);
  if (prefix !== "key") {
    throw new NmkError(path, `unknown prefix \`${prefix}:\` (only \`key:\` exists)`);
  }
  if (value === "" || [...value].length > 32) {
    throw new NmkError(path, "empty or too long value after `key:`");
  }
}

function parseChord(value: unknown, path: string): Chord {
  const one = (v: unknown): KeyName => {
    if (typeof v !== "string") throw new NmkError(path, "a key name is expected");
    if (!(KEYS as readonly string[]).includes(v)) {
      throw new NmkError(path, `unknown calculator key \`${v}\``);
    }
    return v as KeyName;
  };
  if (value === null) return null;
  if (Array.isArray(value)) {
    if (value.length < 1 || value.length > 4) {
      throw new NmkError(path, "a chord has 1 to 4 keys");
    }
    const chord: KeyName[] = [];
    for (const item of value) {
      const key = one(item);
      if (chord.includes(key)) throw new NmkError(path, `key \`${key}\` repeated`);
      chord.push(key);
    }
    return chord;
  }
  return [one(value)];
}

function parseRule(value: unknown, path: string): RawRule {
  if (!isObject(value)) throw new NmkError(path, "an object is expected");
  allowOnly(value, path, ["gesture", "fingers", "key", "while_held"]);
  const name = value.gesture;
  if (typeof name !== "string") throw new NmkError(`${path}.gesture`, "gesture required");
  if (!(GESTURES as readonly string[]).includes(name)) {
    throw new NmkError(`${path}.gesture`, `unknown gesture \`${name}\``);
  }
  const gesture = name as GestureName;
  let fingers = 1;
  if ("fingers" in value) {
    const n = value.fingers;
    if (typeof n !== "number" || !Number.isInteger(n) || n < 1 || n > 3) {
      throw new NmkError(`${path}.fingers`, "1, 2 or 3 is expected");
    }
    fingers = n;
  }
  if (!("key" in value)) {
    throw new NmkError(`${path}.key`, "key required (null to remove the default rule)");
  }
  const keys = parseChord(value.key, `${path}.key`);
  let whileHeld = false;
  if ("while_held" in value) {
    if (typeof value.while_held !== "boolean") {
      throw new NmkError(`${path}.while_held`, "true or false is expected");
    }
    if (value.while_held && gesture !== "long_press") {
      throw new NmkError(`${path}.while_held`, "reserved for long_press");
    }
    whileHeld = value.while_held;
  }
  return { gesture, fingers, keys, whileHeld };
}

const SETTINGS: [string, keyof TouchSettings, number, number][] = [
  ["swipe_distance", "swipeDistance", 5, 1000],
  ["long_press_ms", "longPressMs", 50, 10_000],
  ["double_tap_ms", "doubleTapMs", 50, 5_000],
  ["press_ms", "pressMs", 10, 5_000],
];

/** A mapping that was read, completed with the default bindings if the file asks for it. */
export class KeyMap {
  private constructor(
    readonly name: string | null,
    private readonly keyboard: Map<string, KeyName[]>,
    readonly settings: TouchSettings,
    readonly rules: readonly TouchRule[],
  ) {}

  /** Reads an NMK file (JSON text or an already parsed value); throws `NmkError`. */
  static parse(source: string | unknown): KeyMap {
    let root: unknown = source;
    if (typeof source === "string") {
      try {
        root = JSON.parse(source);
      } catch (e) {
        throw new NmkError("", `invalid JSON: ${(e as Error).message}`);
      }
    }
    if (!isObject(root)) throw new NmkError("", "the file must be a JSON object");
    allowOnly(root, "", ["nmk", "name", "extends", "keyboard", "touch"]);
    if (!("nmk" in root)) throw new NmkError("nmk", 'format version required ("nmk": 1)');
    if (root.nmk !== NMK_VERSION) {
      throw new NmkError(
        "nmk",
        `version ${JSON.stringify(root.nmk)} is not supported (only ${NMK_VERSION} is)`,
      );
    }
    let name: string | null = null;
    if ("name" in root) {
      if (typeof root.name !== "string" || [...root.name].length > 100) {
        throw new NmkError("name", "a string of at most 100 characters is expected");
      }
      name = root.name;
    }
    let extendsDefault = true;
    if ("extends" in root) {
      if (root.extends === "none") extendsDefault = false;
      else if (root.extends !== "default") throw new NmkError("extends", "`default` or `none` is expected");
    }

    const keyboard: [string, Chord][] = [];
    if ("keyboard" in root) {
      if (!isObject(root.keyboard)) throw new NmkError("keyboard", "an object is expected");
      for (const [id, value] of Object.entries(root.keyboard)) {
        const path = `keyboard.${id}`;
        checkHostKey(id, path);
        keyboard.push([id, parseChord(value, path)]);
      }
    }

    const given: Partial<TouchSettings> = {};
    const rules: RawRule[] = [];
    if ("touch" in root) {
      const touch = root.touch;
      if (!isObject(touch)) throw new NmkError("touch", "an object is expected");
      allowOnly(touch, "touch", [...SETTINGS.map(([field]) => field), "rules"]);
      for (const [field, property, min, max] of SETTINGS) {
        if (!(field in touch)) continue;
        const n = touch[field];
        if (!isCount(n) || n < min || n > max) {
          throw new NmkError(`touch.${field}`, `an integer from ${min} to ${max} is expected`);
        }
        given[property] = n;
      }
      if ("rules" in touch) {
        if (!Array.isArray(touch.rules)) throw new NmkError("touch.rules", "a list is expected");
        touch.rules.forEach((value, i) => {
          const rule = parseRule(value, `touch.rules[${i}]`);
          if (rules.some((r) => r.gesture === rule.gesture && r.fingers === rule.fingers)) {
            throw new NmkError(
              `touch.rules[${i}]`,
              `duplicate rule for ${rule.gesture} with ${rule.fingers} finger(s)`,
            );
          }
          rules.push(rule);
        });
      }
    }

    const base = extendsDefault ? KeyMap.default() : null;
    const merged = new Map(base?.keyboard);
    for (const [id, chord] of keyboard) {
      if (chord) merged.set(id, chord);
      else merged.delete(id);
    }
    const settings: TouchSettings = { ...(base?.settings ?? DEFAULT_SETTINGS), ...given };
    let all = [...(base?.rules ?? [])];
    for (const rule of rules) {
      all = all.filter((r) => !(r.gesture === rule.gesture && r.fingers === rule.fingers));
      if (rule.keys) all.push({ ...rule, keys: rule.keys });
    }
    return new KeyMap(name, merged, settings, all);
  }

  private static defaultMap: KeyMap | null = null;

  /** The default key mapping. */
  static default(): KeyMap {
    if (!KeyMap.defaultMap) {
      const source = { ...DEFAULT_NMK, extends: "none" };
      KeyMap.defaultMap = KeyMap.parse(source);
    }
    return KeyMap.defaultMap;
  }

  /** Calculator keys for a computer key; the position (`code`) takes precedence over the character (`key`). */
  resolve(code: string, key: string): readonly KeyName[] | undefined {
    return (code ? this.keyboard.get(code) : undefined) ?? this.keyboard.get(`key:${key}`);
  }

  // ---- modification (mappings are immutable: each change returns a new one) ----------------

  private derive(patch: {
    name?: string | null;
    keyboard?: Map<string, KeyName[]>;
    settings?: Partial<TouchSettings>;
    rules?: readonly TouchRule[];
  }): KeyMap {
    return new KeyMap(
      patch.name === undefined ? this.name : patch.name,
      patch.keyboard ?? new Map(this.keyboard),
      { ...this.settings, ...patch.settings },
      patch.rules ?? this.rules,
    );
  }

  /** Names the mapping (`null`: unnamed). */
  withName(name: string | null): KeyMap {
    return this.derive({ name });
  }

  /** Binds a computer key (`KeyW`, `key:e`) to calculator keys; `null` removes the binding. */
  withBinding(host: string, chord: readonly KeyName[] | null): KeyMap {
    checkHostKey(host, host);
    const keyboard = new Map(this.keyboard);
    if (chord === null || chord.length === 0) keyboard.delete(host);
    else keyboard.set(host, parseChord([...chord], host) as KeyName[]);
    return this.derive({ keyboard });
  }

  /** Replaces (or adds) the rule for this gesture with this number of fingers; `keys` set to `null` removes it. */
  withRule(rule: { gesture: GestureName; fingers?: number; keys: readonly KeyName[] | null; whileHeld?: boolean }): KeyMap {
    const fingers = rule.fingers ?? 1;
    const rules = this.rules.filter((r) => !(r.gesture === rule.gesture && r.fingers === fingers));
    if (rule.keys && rule.keys.length > 0) {
      const whileHeld = rule.whileHeld ?? false;
      parseRule(
        { gesture: rule.gesture, fingers, key: [...rule.keys], while_held: whileHeld },
        `rule ${rule.gesture}`,
      );
      rules.push({ gesture: rule.gesture, fingers, keys: [...rule.keys], whileHeld });
    }
    return this.derive({ rules });
  }

  /** Changes touch settings (distances and durations), with the same limits as in a file. */
  withSettings(patch: Partial<TouchSettings>): KeyMap {
    for (const [field, property, min, max] of SETTINGS) {
      const n = patch[property];
      if (n !== undefined && (!isCount(n) || n < min || n > max)) {
        throw new NmkError(`touch.${field}`, `an integer from ${min} to ${max} is expected`);
      }
    }
    return this.derive({ settings: patch });
  }

  /** What presses this calculator key: computer keys and gestures. */
  sourcesOf(key: KeyName): { keyboard: string[]; rules: TouchRule[] } {
    return {
      keyboard: this.entries()
        .filter(([, chord]) => chord.includes(key))
        .map(([id]) => id),
      rules: this.rules.filter((r) => r.keys.includes(key)),
    };
  }

  /**
   * The mapping as an NMK file, standalone (`"extends": "none"`): it reloads identically
   * whatever the default key mapping of the nwasabi version reading it.
   */
  toNmk(): object {
    const keyboard: Record<string, string | string[]> = {};
    for (const [id, chord] of this.entries()) keyboard[id] = chord.length === 1 ? chord[0]! : [...chord];
    return {
      nmk: NMK_VERSION,
      ...(this.name ? { name: this.name } : {}),
      extends: "none",
      keyboard,
      touch: {
        swipe_distance: this.settings.swipeDistance,
        long_press_ms: this.settings.longPressMs,
        double_tap_ms: this.settings.doubleTapMs,
        press_ms: this.settings.pressMs,
        rules: this.rules.map((r) => ({
          gesture: r.gesture,
          fingers: r.fingers,
          key: r.keys.length === 1 ? r.keys[0] : [...r.keys],
          ...(r.whileHeld ? { while_held: true } : {}),
        })),
      },
    };
  }

  /** The keyboard bindings, sorted by identifier. */
  entries(): [string, readonly KeyName[]][] {
    return [...this.keyboard.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));
  }

  /** The full mapping, in the form produced by `nwasabi-cli keys --nmk --json` (used by tests). */
  toJSON(): unknown {
    const keyboard: Record<string, string[]> = {};
    for (const [id, chord] of this.entries()) keyboard[id] = [...chord];
    return {
      name: this.name,
      keyboard,
      touch: {
        swipe_distance: this.settings.swipeDistance,
        long_press_ms: this.settings.longPressMs,
        double_tap_ms: this.settings.doubleTapMs,
        press_ms: this.settings.pressMs,
        rules: this.rules.map((r) => ({
          gesture: r.gesture,
          fingers: r.fingers,
          key: [...r.keys],
          while_held: r.whileHeld,
        })),
      },
    };
  }
}

const DEFAULT_SETTINGS: TouchSettings = {
  swipeDistance: 40,
  longPressMs: 500,
  doubleTapMs: 300,
  pressMs: 80,
};

// Copy of `src/keymap/default.nmk` (a test checks that they are identical).
export const DEFAULT_NMK = {
  "nmk": 1,
  "name": "Default",
  "extends": "none",
  "keyboard": {
    "key:ArrowUp": "up",
    "key:ArrowDown": "down",
    "key:ArrowLeft": "left",
    "key:ArrowRight": "right",
    "key:Enter": "ok",
    "key: ": "ok",
    "key:Backspace": "backspace",
    "key:Escape": "back",
    "key:Home": "home",
    "key:Shift": "shift",
    "key:Control": "alpha",
    "key:0": "zero",
    "key:1": "one",
    "key:2": "two",
    "key:3": "three",
    "key:4": "four",
    "key:5": "five",
    "key:6": "six",
    "key:7": "seven",
    "key:8": "eight",
    "key:9": "nine",
    "key:+": "plus",
    "key:-": "minus",
    "key:*": "multiplication",
    "key:/": "division",
    "key:.": "dot",
    "key:,": "comma",
    "key:(": "left_parenthesis",
    "key:)": "right_parenthesis",
    "key:e": "exe"
  },
  "touch": {
    "rules": [
      {
        "gesture": "swipe_left",
        "key": "left"
      },
      {
        "gesture": "swipe_right",
        "key": "right"
      },
      {
        "gesture": "swipe_up",
        "key": "up"
      },
      {
        "gesture": "swipe_down",
        "key": "down"
      },
      {
        "gesture": "tap",
        "key": "ok"
      },
      {
        "gesture": "u_turn",
        "key": "back"
      }
    ]
  }
};
