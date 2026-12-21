//! Errors when reading an ELF file.

use thiserror::Error;

/// What can prevent reading a relocatable ELF file (`.o`, so a `.nwa`).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ElfError {
    /// The file ends before the end of a structure; `0` says which one.
    #[error("truncated ELF file: {0}")]
    Truncated(&'static str),
    /// The first four bytes are not `\x7fELF`.
    #[error("not an ELF file")]
    NotElf,
    /// 64-bit ELF file (or unknown class): only 32-bit is supported.
    #[error("ELF class {0} not supported (only 32-bit is)")]
    UnsupportedClass(u8),
    /// Big-endian file (or unknown byte order): only little-endian is supported.
    #[error("byte order {0} not supported (only little-endian is)")]
    UnsupportedEndianness(u8),
    /// File that is not a relocatable object (`ET_REL`): value of `e_type`.
    #[error("ELF type {0} not supported (a .nwa is a relocatable object, type 1)")]
    UnsupportedType(u16),
    /// File that does not target ARM (`EM_ARM`): value of `e_machine`.
    #[error("ELF machine {0} not supported (ARM expected, value 40)")]
    UnsupportedMachine(u16),
    /// The file has no section.
    #[error("the ELF file contains no section")]
    NoSections,
    /// The section table or one of the sections goes beyond the file.
    #[error("section {index} is out of the file's bounds")]
    SectionOutOfBounds { index: usize },
    /// A name (of a section or a symbol) is malformed or outside its string table.
    #[error("invalid string: {0}")]
    InvalidString(&'static str),
    /// A symbol points to a reserved section index that is not supported.
    #[error("symbol {symbol} uses the reserved section index {index:#x}")]
    UnsupportedSymbolSection { symbol: usize, index: u16 },
    /// A table (sections, symbols, relocations) exceeds the requested limit.
    #[error("too many {what}: {count} (limit {limit})")]
    TooMany {
        what: &'static str,
        count: usize,
        limit: usize,
    },
    /// Relocation section with explicit addend (`SHT_RELA`): not supported (ARM uses `SHT_REL`).
    #[error("section {section} uses RELA relocations, which are not supported")]
    RelaNotSupported { section: usize },
    /// Malformed relocation section or symbol table.
    #[error("section {section} malformed: {what}")]
    Malformed { section: usize, what: &'static str },
}
