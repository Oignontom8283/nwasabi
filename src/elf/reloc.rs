//! Relocations (`SHT_REL`, implicit addend stored in the section content).

/// ARM relocation types (ELF for the Arm Architecture, `R_ARM_*`) used by Thumb-2 code.
pub const R_ARM_NONE: u8 = 0;
pub const R_ARM_ABS32: u8 = 2;
pub const R_ARM_REL32: u8 = 3;
pub const R_ARM_THM_CALL: u8 = 10;
pub const R_ARM_THM_JUMP24: u8 = 30;
pub const R_ARM_TARGET1: u8 = 38;
pub const R_ARM_PREL31: u8 = 42;
pub const R_ARM_THM_MOVW_ABS_NC: u8 = 47;
pub const R_ARM_THM_MOVT_ABS: u8 = 48;

/// A relocation entry: "at `offset` in the target section, patch according to the symbol".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relocation {
    /// Position to patch, relative to the start of the target section.
    pub offset: u32,
    /// Index of the symbol in the symbol table.
    pub symbol: u32,
    /// `R_ARM_*` type.
    pub kind: u8,
}
