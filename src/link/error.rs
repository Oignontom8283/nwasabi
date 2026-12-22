//! Linking errors.

use thiserror::Error;

use super::relocate::RelocError;
use crate::elf::ElfError;

/// What can prevent an application from being linked.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LinkError {
    /// The `.nwa` file is not a readable ARM ELF object.
    #[error("unreadable .nwa file: {0}")]
    Elf(#[from] ElfError),
    /// A section required by the external app format is missing.
    #[error("required section missing: {0}")]
    MissingSection(&'static str),
    /// `.rodata.eadk_api_level` must contain exactly one 32-bit integer.
    #[error("eadk_api_level must be 4 bytes, it is {size}")]
    InvalidApiLevel { size: u32 },
    /// A symbol is used but defined nowhere.
    #[error("undefined symbol: {name} (used by {referenced_from})")]
    UndefinedSymbol {
        name: String,
        referenced_from: String,
    },
    /// The application uses `eadk_external_data` but no external data was provided.
    #[error("the application uses eadk_external_data: external data must be provided")]
    MissingExternalData,
    /// A relocation could not be applied.
    #[error("cannot relocate in {section}+{offset:#x} to {symbol}: {error:?}")]
    Relocation {
        section: String,
        offset: u32,
        symbol: String,
        error: RelocError,
    },
    /// A live symbol points to a discarded section (abnormal case).
    #[error("symbol {symbol} points to the removed section {section}")]
    DiscardedSection { symbol: String, section: String },
    /// The program does not fit in the available flash area.
    #[error("the application takes {needed} bytes of flash, {available} available")]
    FlashOverflow { needed: u64, available: u32 },
    /// The application data does not fit in the available RAM.
    #[error("the application takes {needed} bytes of RAM, {available} available")]
    RamOverflow { needed: u64, available: u32 },
    /// ELF feature not supported (e.g. thread-local variables).
    #[error("not supported: {0}")]
    Unsupported(&'static str),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relocation_error_names_the_place_and_the_cause() {
        let error = LinkError::Relocation {
            section: ".text.main".into(),
            offset: 0x10,
            symbol: "f".into(),
            error: RelocError::OutOfSection,
        };
        assert_eq!(
            error.to_string(),
            "cannot relocate in .text.main+0x10 to f: OutOfSection"
        );
    }
}
