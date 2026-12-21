// The calculator's keys (names from the EADK API, without the `eadk_key_` prefix).

export const KEYS = [
  "left", "up", "down", "right", "ok", "back", "home", "on_off", "shift", "alpha", "xnt", "var",
  "toolbox", "backspace", "exp", "ln", "log", "imaginary", "comma", "power", "sine", "cosine",
  "tangent", "pi", "sqrt", "square", "seven", "eight", "nine", "left_parenthesis",
  "right_parenthesis", "four", "five", "six", "multiplication", "division", "one", "two", "three",
  "plus", "minus", "zero", "dot", "ee", "ans", "exe",
] as const;

/** Name of a calculator key. */
export type KeyName = (typeof KEYS)[number];
