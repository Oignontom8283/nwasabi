//! Inspection: reading back, from the emulated memory, the OS structures as an app
//! would see them.
//!
//! Everything is read **from memory**, not from the configuration: if an app (or the host)
//! overwrites a header, the inspection shows it. Each structure therefore comes with its
//! address and a validity flag rather than being hidden when it is damaged.

mod read;

pub use read::{detect_sram_base, read_structures};

use crate::device::AppEntry;
use crate::structures::{KernelHeader, SlotHeader, SlotInfo, UserlandHeader, VectorTable};

/// A structure read from memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found<T> {
    /// Address where it was read.
    pub address: u32,
    pub value: T,
    /// Are the structure's magics (and pointers) in place?
    pub valid: bool,
}

/// Family of models that can be told apart from the location of SRAM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelClass {
    /// SRAM at `0x2000_0000`: N0110 or N0115 (they are not told apart by memory).
    N0110OrN0115,
    /// SRAM at `0x2400_0000`.
    N0120,
}

/// The filesystem in RAM, seen from the outside: its magics and the size of the first
/// record. (Reading the files themselves will come with the file API.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageView {
    pub address: u32,
    pub size: u32,
    pub header_magic_ok: bool,
    pub footer_magic_ok: bool,
    /// Size of the first record (0: the filesystem is empty).
    pub first_record_size: u16,
}

/// Everything the inspection finds in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Structures {
    pub sram_base: Option<u32>,
    pub model_class: Option<ModelClass>,
    pub slot_info: Option<Found<SlotInfo>>,
    pub slot_header: Option<Found<SlotHeader>>,
    pub kernel_header: Option<Found<KernelHeader>>,
    pub userland_header: Option<Found<UserlandHeader>>,
    pub vector_table: Option<Found<VectorTable>>,
    pub storage: Option<StorageView>,
    /// Device name, as written in flash (empty if no name is set).
    pub device_name: Option<String>,
    pub apps: Vec<AppEntry>,
}
