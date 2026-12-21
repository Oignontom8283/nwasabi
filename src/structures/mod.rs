//! The data structures that the OS leaves in memory and that apps read.
//!
//! Each one can write itself as bytes (to build the image of a device) and be read back from
//! bytes (to inspect memory as the app sees it). All integers are
//! little-endian. Field names follow Epsilon's terminology.

mod app;
mod bytes;
mod kernel;
mod slot;
mod userland;

pub use app::{APP_HEADER_SIZE, APP_MAGIC, AppHeader};
pub use kernel::{
    KERNEL_HEADER_MAGIC, KERNEL_HEADER_SIZE, KernelHeader, SLOT_HEADER_SIZE, SlotHeader,
};
pub use slot::{SLOT_INFO_MAGIC, SLOT_INFO_SIZE, SlotInfo};
pub use userland::{
    TRAMPOLINE_TABLE_OFFSET, USERLAND_HEADER_MAGIC, USERLAND_HEADER_SIZE, UserlandHeader,
    VectorTable,
};

/// Magic that surrounds the filesystem in RAM (before and after its buffer).
pub const STORAGE_MAGIC: u32 = 0xee0b_ddba;
