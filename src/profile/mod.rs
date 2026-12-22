//! Profile of a firmware: everything that changes from one calculator model or one version
//! of Epsilon and that apps can observe (addresses of structures, versions,
//! identifiers...).
//!
//! None of this must be hard-coded elsewhere in nwasabi: the address of the
//! `UserlandHeader`, for example, depends on the firmware version and not only on the model.

mod firmware;
mod layout;
mod presets;

pub use firmware::{FirmwareProfile, ProfileError, Provenance};
pub use layout::{
    EXTERNAL_APP_SECTOR, EXTERNAL_FLASH_BASE, EXTERNAL_FLASH_SIZE, PERSISTING_BYTES_SIZE,
    SLOT_B_OFFSET, Slot, SlotLayout,
};

/// Calculator model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Model {
    N0110,
    N0115,
    N0120,
}

impl Model {
    /// Internal commercial name (`N0110`...).
    pub fn name(self) -> &'static str {
        match self {
            Self::N0110 => "N0110",
            Self::N0115 => "N0115",
            Self::N0120 => "N0120",
        }
    }

    /// Start of SRAM, where the `SlotInfo` is.
    pub fn sram_base(self) -> u32 {
        match self {
            Self::N0110 | Self::N0115 => 0x2000_0000,
            Self::N0120 => 0x2400_0000,
        }
    }

    /// The three models.
    pub const ALL: [Model; 3] = [Self::N0110, Self::N0115, Self::N0120];
}
