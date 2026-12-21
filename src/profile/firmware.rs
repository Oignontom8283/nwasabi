//! The profile of a firmware and its consistency checks.

use thiserror::Error;

use super::Model;
use super::layout::{EXTERNAL_FLASH_BASE, EXTERNAL_FLASH_SIZE, Slot, SlotLayout};

/// Size of a version or commit string in the headers (bytes, NUL included).
pub const HEADER_STRING_SIZE: usize = 8;
/// Length of the serial number copied by the matching system call.
pub const SERIAL_NUMBER_LEN: usize = 16;
/// Size of the device name region (bytes, NUL included).
pub const DEVICE_NAME_SIZE: usize = 1024;

/// Where the values of a profile come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provenance {
    /// Values read from a real firmware.
    Measured { source: &'static str },
    /// Values derived from a measured profile, assuming the same layout: to be confirmed
    /// with a real firmware of the target model.
    Derived { from: &'static str },
}

/// Everything that varies between models and versions and that apps can observe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareProfile {
    pub model: Model,
    pub provenance: Provenance,

    /// Epsilon version (e.g. `26.4.0`).
    pub software_version: String,
    /// Userland version that the kernel expects, written in the `UserlandHeader` (the same as
    /// `software_version` on an up-to-date device; it differs after a partial update).
    pub expected_userland_version: String,
    /// Build commit identifier (7 characters).
    pub commit_hash: String,
    /// Security level of the slot (protection against going back to an older version).
    pub security_level: u32,
    /// Size of the signed payload of the slot, starting at byte 8.
    pub payload_length: u32,

    /// The two slots (A and B), at addresses offset by half of the flash.
    pub slot_a: SlotLayout,
    pub slot_b: SlotLayout,
    /// Slot that the device runs: it is the one that the `SlotInfo` points to and whose apps
    /// region is published to apps.
    pub active_slot: Slot,

    /// Size of SRAM.
    pub sram_size: u32,
    /// Size of the part of SRAM reserved for the kernel, at the end of SRAM.
    pub kernel_sram_size: u32,
    /// Address of the filesystem in RAM (its leading magic) and size of its buffer.
    pub storage_address: u32,
    pub storage_size: u32,
    /// RAM usable by external apps `[start, end)`.
    pub apps_ram: (u32, u32),
    /// Initial value of the userland stack pointer (and so of the app).
    pub process_stack_start: u32,
    /// Initial value of the kernel stack pointer.
    pub kernel_stack_start: u32,
    /// Processor frequency in normal operation, in MHz (read from the kernel: SysTick is
    /// set for it).
    pub cpu_mhz: u32,

    /// FCC ID shown in "About".
    pub fcc_id: String,
    pub pcb_version: u32,
    /// Serial number (16 characters).
    pub serial_number: String,
    /// Device name (empty until the user has chosen one).
    pub device_name: String,
}

/// An inconsistency in a profile.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProfileError {
    /// A string is too long or not ASCII.
    #[error("invalid {field}: {value:?}")]
    BadString { field: &'static str, value: String },
    /// An address or a range goes outside the region where it should be.
    #[error("{field} is outside the expected region")]
    OutOfBounds { field: &'static str },
    /// Two ranges that must not overlap do overlap.
    #[error("{first} overlaps {second}")]
    Overlap {
        first: &'static str,
        second: &'static str,
    },
}

impl FirmwareProfile {
    /// Start of SRAM (address of the `SlotInfo`).
    pub fn sram_base(&self) -> u32 {
        self.model.sram_base()
    }

    /// Start of kernel SRAM (inaccessible to apps).
    pub fn kernel_sram_base(&self) -> u32 {
        self.sram_base() + self.sram_size - self.kernel_sram_size
    }

    /// Address of the `SlotInfo`: the very first address of SRAM.
    pub fn slot_info_address(&self) -> u32 {
        self.sram_base()
    }

    /// Layout of the requested slot.
    pub fn slot(&self, slot: Slot) -> &SlotLayout {
        match slot {
            Slot::A => &self.slot_a,
            Slot::B => &self.slot_b,
        }
    }

    /// Layout of the slot that the device runs.
    pub fn active(&self) -> &SlotLayout {
        self.slot(self.active_slot)
    }

    /// Address of the userland function table (`UserlandHeader` + 0x38) of the active slot:
    /// the flashing tool passes it to the linker for `eadk_display_draw_string`.
    pub fn trampoline_address(&self) -> u32 {
        self.active().userland_header + 0x38
    }

    /// Start and end of the external apps region of the active slot.
    pub fn apps_flash(&self) -> (u32, u32) {
        self.active().apps_flash
    }

    /// Apps RAM region: start and size.
    pub fn apps_ram_len(&self) -> u32 {
        self.apps_ram.1 - self.apps_ram.0
    }

    /// Checks the internal consistency of the profile.
    pub fn validate(&self) -> Result<(), Vec<ProfileError>> {
        let mut errors = Vec::new();
        let ascii = |s: &str, max: usize| s.is_ascii() && s.len() <= max && !s.contains('\0');
        for (field, value, max) in [
            (
                "software_version",
                &self.software_version,
                HEADER_STRING_SIZE - 1,
            ),
            (
                "expected_userland_version",
                &self.expected_userland_version,
                HEADER_STRING_SIZE - 1,
            ),
            ("commit_hash", &self.commit_hash, HEADER_STRING_SIZE - 1),
            ("fcc_id", &self.fcc_id, 31),
            ("device_name", &self.device_name, DEVICE_NAME_SIZE - 1),
        ] {
            if !ascii(value, max) {
                errors.push(ProfileError::BadString {
                    field,
                    value: value.clone(),
                });
            }
        }
        if !self.serial_number.is_ascii() || self.serial_number.len() != SERIAL_NUMBER_LEN {
            errors.push(ProfileError::BadString {
                field: "serial_number",
                value: self.serial_number.clone(),
            });
        }

        let flash_end = EXTERNAL_FLASH_BASE + EXTERNAL_FLASH_SIZE;
        for (name, slot) in [("slot_a", &self.slot_a), ("slot_b", &self.slot_b)] {
            let inside = |a: u32| (EXTERNAL_FLASH_BASE..flash_end).contains(&a);
            let ordered = slot.origin < slot.kernel_header
                && slot.kernel_header < slot.userland_header
                && slot.userland_header < slot.apps_flash.0
                && slot.apps_flash.0 < slot.apps_flash.1
                && slot.apps_flash.1 <= slot.persisting_bytes.0
                && slot.persisting_bytes.0 < slot.persisting_bytes.1
                && slot.persisting_bytes.1 <= flash_end;
            let name_inside = slot.device_name.0 >= slot.persisting_bytes.0
                && slot.device_name.0 < slot.device_name.1
                && slot.device_name.1 <= slot.persisting_bytes.1;
            if !(inside(slot.origin) && ordered && name_inside) {
                errors.push(ProfileError::OutOfBounds {
                    field: if name == "slot_a" { "slot_a" } else { "slot_b" },
                });
            }
        }
        if self.slot_a.persisting_bytes.1 > self.slot_b.origin {
            errors.push(ProfileError::Overlap {
                first: "slot_a",
                second: "slot_b",
            });
        }

        // RAM: SlotInfo, filesystem, apps RAM, stack, kernel part.
        let base = self.sram_base();
        let sram_end = base + self.sram_size;
        let storage_end = self.storage_address + 4 + self.storage_size + 4;
        if self.storage_address < base + 16 || storage_end > self.apps_ram.0 {
            errors.push(ProfileError::OutOfBounds { field: "storage" });
        }
        if self.apps_ram.0 >= self.apps_ram.1 || self.apps_ram.1 > self.process_stack_start {
            errors.push(ProfileError::OutOfBounds { field: "apps_ram" });
        }
        if self.process_stack_start >= self.kernel_sram_base()
            || self.kernel_stack_start <= self.kernel_sram_base()
            || self.kernel_stack_start > sram_end
        {
            errors.push(ProfileError::OutOfBounds { field: "stack" });
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}
