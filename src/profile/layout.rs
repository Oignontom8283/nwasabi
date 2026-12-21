//! Layout of the external flash of a NumWorks device (the same for the three models).

/// Start of the external flash (8 MiB), where Epsilon's two "slots" live.
pub const EXTERNAL_FLASH_BASE: u32 = 0x9000_0000;
/// Size of the external flash.
pub const EXTERNAL_FLASH_SIZE: u32 = 0x80_0000;
/// Offset of slot B relative to slot A (half of the flash).
pub const SLOT_B_OFFSET: u32 = 0x40_0000;
/// Size of a sector of the external flash: apps are aligned on it.
pub const EXTERNAL_APP_SECTOR: u32 = 0x1_0000;
/// Size of the persistent bytes region (device name, exam mode state).
pub const PERSISTING_BYTES_SIZE: u32 = 0x1_0000;

/// One of Epsilon's two slots. A device runs one or the other: on the measured devices,
/// the active slot varies (see `docs`: hardware measurements).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    A,
    B,
}

/// Where the structures of a slot (A or B) of the firmware are.
///
/// A slot contains, in this order: an 8-byte header (security level, size), the
/// kernel (with the `KernelHeader` right after the header), possibly a copy of the bootloader,
/// the userland (with the `UserlandHeader` at its start), then the external apps region, and
/// finally the persistent bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotLayout {
    /// Address of the start of the slot (security header).
    pub origin: u32,
    /// Address of the `KernelHeader`.
    pub kernel_header: u32,
    /// Address of the `UserlandHeader`.
    pub userland_header: u32,
    /// Flash region reserved for external apps `[start, end)`.
    pub apps_flash: (u32, u32),
    /// Device name region `[start, end)`.
    pub device_name: (u32, u32),
    /// Persistent bytes region (name + exam mode state).
    pub persisting_bytes: (u32, u32),
}

impl SlotLayout {
    /// Same layout, shifted by `delta` bytes (slot B is slot A shifted by [`SLOT_B_OFFSET`]).
    pub fn shifted(&self, delta: u32) -> Self {
        let sh = |(a, b): (u32, u32)| (a + delta, b + delta);
        Self {
            origin: self.origin + delta,
            kernel_header: self.kernel_header + delta,
            userland_header: self.userland_header + delta,
            apps_flash: sh(self.apps_flash),
            device_name: sh(self.device_name),
            persisting_bytes: sh(self.persisting_bytes),
        }
    }
}
