// Drawing of the calculator, with the proportions and key positions of a real NumWorks: reference frame of
// 1160 × 2220, screen 776 × 582 (4:3), keys of 129 × 87 (rows of six) or 156 × 101 (rows of five).
// The dimensions and positions come from the published layout of the Omega simulator (facts of
// geometry, which cannot be changed: they are the device's); the shapes, colors and drawings are our own.

import type { KeyName } from "@nwasabi/js";

// The key and screen reference frame goes from 0 to 1160 × 2220; the view is cropped around the case so that there is little
// margin between the edge and the keys: at equal page size, the screen and the keys are larger.
export const VIEW = { x: 36, y: 14, width: 1088, height: 2180 };
export const BODY = { ...VIEW, radius: 84 };
export const BEZEL = { x: 152, y: 151, width: 856, height: 662, radius: 40 };
/** The screen: 776 × 582, i.e. 4:3 like the 320 × 240 pixels. */
export const SCREEN = { x: 192, y: 191, width: 776, height: 582 };

/** The two arms of the directional cross (rounded rectangles drawn under the keys). */
export const CROSS = [
  { x: 133, y: 983, width: 282, height: 87, radius: 43 },
  { x: 231, y: 886, width: 87, height: 280, radius: 43 },
];

// The drawings of the home, on/off and back keys are files in `assets/icons/`: we read their path (the `d` attribute).
const ICONS = import.meta.glob("../../assets/icons/*.svg", { query: "?raw", import: "default", eager: true }) as Record<string, string>;
const pathOf = (name: string): string => /\sd="([^"]+)"/.exec(ICONS[`../../assets/icons/${name}.svg`] ?? "")?.[1] ?? "";
const GLYPHS = { home: pathOf("home"), power: pathOf("power"), back: pathOf("back") };

export interface CalcKey {
  /** EADK name of the key. */
  name: KeyName;
  label: string;
  /** Captions above: second function (shift) and letter (alpha). */
  shift?: string;
  alpha?: string;
  style: "plain" | "mod" | "small" | "nav" | "home" | "power";
  glyph?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  round?: boolean;
}

// [EADK name, label, shift caption, alpha letter, style]
type Item = readonly [KeyName, string, string, string, ("mod" | "small")?];
const ROW_X6 = [133, 286, 439, 592, 745, 898];
const ROW_X5 = [133, 317, 502, 686, 871];
const row = (xs: number[], y: number, width: number, height: number, items: Item[]): CalcKey[] =>
  items.map(([name, label, shift, alpha, style], i) => ({ name, label, shift, alpha, style: style ?? "plain", x: xs[i] ?? 0, y, width, height }));
const row6 = (y: number, items: Item[]) => row(ROW_X6, y, 129, 87, items);
const row5 = (y: number, items: Item[]) => row(ROW_X5, y, 156, 101, items);

const PLAIN = [
  ...row6(1210, [["shift", "shift", "", "", "mod"], ["alpha", "alpha", "lock", "", "mod"], ["xnt", "x,n,t", "cut", ":"], ["var", "var", "copy", ";"], ["toolbox", "toolbox", "paste", '"', "small"], ["backspace", "⌫", "clear", "%"]]),
  ...row6(1332, [["exp", "eˣ", "[", "A"], ["ln", "ln", "]", "B"], ["log", "log", "{", "C"], ["imaginary", "i", "}", "D"], ["comma", ",", "_", "E"], ["power", "xʸ", "sto→", "F"]]),
  ...row6(1455, [["sine", "sin", "asin", "G"], ["cosine", "cos", "acos", "H"], ["tangent", "tan", "atan", "I"], ["pi", "π", "=", "J"], ["sqrt", "√", "<", "K"], ["square", "x²", ">", "L"]]),
  ...row5(1578, [["seven", "7", "", "M"], ["eight", "8", "", "N"], ["nine", "9", "", "O"], ["left_parenthesis", "(", "", "P"], ["right_parenthesis", ")", "", "Q"]]),
  ...row5(1715, [["four", "4", "", "R"], ["five", "5", "", "S"], ["six", "6", "", "T"], ["multiplication", "×", "", "U"], ["division", "÷", "", "V"]]),
  ...row5(1851, [["one", "1", "", "W"], ["two", "2", "", "X"], ["three", "3", "", "Y"], ["plus", "+", "", "Z"], ["minus", "−", "", ""]]),
  ...row5(1988, [["zero", "0", "", "?"], ["dot", ".", "", "!"], ["ee", "×10ˣ", "", ""], ["ans", "Ans", "", ""], ["exe", "EXE", "", ""]]),
];

/** All the keys. */
export const KEYS: CalcKey[] = [
  ...PLAIN,
    // Navigation: cross on the left, home and on/off in the middle, OK and back on the right.
  { name: "left", label: "◀", style: "nav", x: 133, y: 983, width: 140, height: 87 },
  { name: "up", label: "▲", style: "nav", x: 231, y: 886, width: 87, height: 140 },
  { name: "down", label: "▼", style: "nav", x: 231, y: 1026, width: 87, height: 140 },
  { name: "right", label: "▶", style: "nav", x: 275, y: 983, width: 140, height: 87 },
  { name: "ok", label: "OK", style: "plain", x: 745, y: 963, width: 129, height: 129, round: true },
  { name: "back", label: "back", style: "plain", glyph: GLYPHS.back, x: 898, y: 963, width: 129, height: 129, round: true },
  { name: "home", label: "home", style: "home", glyph: GLYPHS.home, x: 502, y: 908, width: 156, height: 101 },
  { name: "on_off", label: "on/off", style: "power", glyph: GLYPHS.power, x: 502, y: 1044, width: 156, height: 101 },
];

export const KEY_BY_NAME: Record<string, CalcKey | undefined> = Object.fromEntries(KEYS.map((k) => [k.name, k]));
