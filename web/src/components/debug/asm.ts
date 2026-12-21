// A disassembled instruction, as the module's `disasm` command returns it.
export interface AsmLine {
  address: number;
  size: number;
  /** The half-words of the instruction, in hexadecimal. */
  hex: string;
  mnemonic: string;
  operands: string;
  /** Address targeted by a jump, a call or a PC-relative read. */
  target?: number;
  target_symbol?: string;
  /** Name of the function that starts here. */
  label?: string;
}
