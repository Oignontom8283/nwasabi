// What each instruction does, for the tooltip of the disassembled code; and the kind of jump of an instruction.
// The texts come from the UI's language files (`asm` in `locales/*.json`).

/** The texts of the tooltips, in the UI's language (`asm` in `locales/*.json`). */
export interface AsmTexts {
  /** For `.word` and `.hword`. */
  data: string;
  /** Contains `{condition}`. */
  onlyIf: string;
  flags: string;
  branch: string;
  /** By condition suffix (`eq`, `ne`…). */
  conditions: Record<string, string>;
  /** By instruction name without condition or suffix. */
  docs: Record<string, string>;
}

export interface Described {
  /** Name of the instruction without condition or suffix. */
  name: string;
  /** What it does. */
  text: string;
  /** Execution condition, if the instruction has one. */
  condition?: string;
  /** Updates the flags (`s` suffix). */
  flags?: boolean;
}

/** Describes a mnemonic as the disassembler writes it (`addeq`, `movs`, `bne`, `vadd.f32`…). */
export function describe(mnemonic: string, texts: AsmTexts): Described | null {
  const { docs: DOCS, conditions: CONDITIONS } = texts;
  const word = mnemonic.toLowerCase().split(".")[0] ?? "";
  if (DOCS[word]) return { name: word, text: DOCS[word] };
  const tryBase = (base: string, condition?: string, flags?: boolean): Described | null =>
    DOCS[base] ? { name: base, text: DOCS[base], condition: condition ? CONDITIONS[condition] : undefined, flags } : null;
  // Condition as a suffix (beq, addne, ldreq…), with or without an `s` before it (addseq does not exist: the `s` comes before the condition).
  const cond = word.slice(-2);
  if (CONDITIONS[cond]) {
    const rest = word.slice(0, -2);
    const found = tryBase(rest, cond) ?? (rest.endsWith("s") ? tryBase(rest.slice(0, -1), cond, true) : null);
    if (found) return found;
  }
  if (word.endsWith("s")) {
    const found = tryBase(word.slice(0, -1), undefined, true);
    if (found) return found;
  }
  // `it`, `ite`, `itt`, `ittee`…: conditional block.
  if (/^it[te]{0,3}$/.test(word)) return { name: "it", text: DOCS.it as string };
  return null;
}

export type JumpKind = "jump" | "branch" | "call" | "return" | "indirect";

/** The kind of jump of an instruction, or `null` if it is not one. */
export function jumpKind(mnemonic: string, operands: string, hasTarget: boolean): JumpKind | null {
  const m = mnemonic.toLowerCase();
  if (m === "bl") return "call";
  if (m === "blx") return hasTarget ? "call" : "indirect";
  if (m === "bx") return /\blr\b/.test(operands) ? "return" : "indirect";
  if ((m === "pop" || m.startsWith("ldm")) && /\bpc\b/.test(operands)) return "return";
  if (m === "tbb" || m === "tbh") return "indirect";
  if (m === "cbz" || m === "cbnz") return "branch";
  if (m === "b") return hasTarget ? "jump" : null;
  if (/^b(eq|ne|cs|cc|hs|lo|mi|pl|vs|vc|hi|ls|ge|lt|gt|le)$/.test(m)) return "branch";
  return null;
}

/** Text of the tooltip of an instruction. */
export function tooltip(mnemonic: string, operands: string, hasTarget: boolean, texts: AsmTexts): string {
  const d = describe(mnemonic, texts);
  const kind = jumpKind(mnemonic, operands, hasTarget);
  if (!d) return mnemonic === ".word" || mnemonic === ".hword" ? texts.data : "";
  const parts = [`${d.name} — ${d.text}`];
  if (d.condition) parts.push(texts.onlyIf.replace("{condition}", d.condition));
  if (d.flags) parts.push(texts.flags);
  if (kind === "branch") parts.push(texts.branch);
  return parts.join("\n");
}
