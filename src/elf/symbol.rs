//! Symbol table.

/// Symbol binding (`st_info >> 4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolBind {
    Local,
    Global,
    Weak,
    Other(u8),
}

impl SymbolBind {
    pub(crate) fn from_info(info: u8) -> Self {
        match info >> 4 {
            0 => Self::Local,
            1 => Self::Global,
            2 => Self::Weak,
            n => Self::Other(n),
        }
    }
}

/// Symbol kind (`st_info & 0xf`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    NoType,
    Object,
    Func,
    Section,
    File,
    Common,
    Tls,
    Other(u8),
}

impl SymbolKind {
    pub(crate) fn from_info(info: u8) -> Self {
        match info & 0xf {
            0 => Self::NoType,
            1 => Self::Object,
            2 => Self::Func,
            3 => Self::Section,
            4 => Self::File,
            5 => Self::Common,
            6 => Self::Tls,
            n => Self::Other(n),
        }
    }
}

/// Where a symbol is defined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolSection {
    /// Not defined here (to be resolved elsewhere).
    Undefined,
    /// Absolute value (`SHN_ABS`): `value` is the address itself.
    Absolute,
    /// Common symbol (`SHN_COMMON`): `value` is the alignment, `size` the size.
    Common,
    /// Defined in the section with the given index.
    Section(usize),
}

/// An ELF symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// Value. For a Thumb function, bit 0 is set (ARM convention).
    pub value: u32,
    pub size: u32,
    pub bind: SymbolBind,
    pub kind: SymbolKind,
    pub section: SymbolSection,
}

impl Symbol {
    pub fn is_defined(&self) -> bool {
        self.section != SymbolSection::Undefined
    }

    pub fn is_weak(&self) -> bool {
        self.bind == SymbolBind::Weak
    }

    /// Thumb function: function symbol whose address has bit 0 set.
    pub fn is_thumb_function(&self) -> bool {
        self.kind == SymbolKind::Func && self.value & 1 == 1
    }
}
