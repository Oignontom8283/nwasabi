//! Building the device content: writing to memory the structures that the OS leaves there.

use crate::link::runtime::{SVC_DRAW_STRING, SVC_EXIT};
use crate::memory::{Memory, MemoryError};
use crate::profile::{FirmwareProfile, SlotLayout};
use crate::structures::{
    KernelHeader, SLOT_INFO_SIZE, STORAGE_MAGIC, SlotHeader, SlotInfo, TRAMPOLINE_TABLE_OFFSET,
    USERLAND_HEADER_MAGIC, USERLAND_HEADER_SIZE, UserlandHeader, VectorTable,
};

/// Offset, from the `UserlandHeader`, of the stub that serves as `drawString`: `svc #0x80 ; bx lr`.
const DRAW_STRING_STUB_OFFSET: u32 = 0x40;
/// Offset of the stub that serves as the userland entry point: `b .` (infinite loop; the userland
/// is never executed, the application is).
const START_STUB_OFFSET: u32 = 0x44;
/// Offset of the application exit stub: `svc #0x89 ; b .`. Its address is where
/// `main` returns to (value of `lr` at launch).
pub const EXIT_STUB_OFFSET: u32 = 0x48;
/// Offset of the FCC ID string (zero-terminated, at most 16 bytes): the
/// simulated kernel returns its address to the `fcc_id` system call.
pub const FCC_ID_OFFSET: u32 = 0x50;
/// Size reserved for the FCC ID, including the final zero.
pub const FCC_ID_SIZE: u32 = 16;

/// Writes the structures of a slot: security header, `KernelHeader`, `UserlandHeader`, vector
/// table (with its two small stubs) and device name.
fn write_slot(
    memory: &mut Memory,
    profile: &FirmwareProfile,
    slot: &SlotLayout,
) -> Result<(), MemoryError> {
    let header = SlotHeader {
        security_level: profile.security_level,
        payload_length: profile.payload_length,
    };
    memory.write_bytes(slot.origin, &header.encode())?;
    let kernel = KernelHeader::new(&profile.software_version, &profile.commit_hash);
    memory.write_bytes(slot.kernel_header, &kernel.encode())?;

    let userland = UserlandHeader {
        header: USERLAND_HEADER_MAGIC,
        expected_software_version: profile.expected_userland_version.clone(),
        storage_address: profile.storage_address,
        storage_size: profile.storage_size,
        external_apps_flash: slot.apps_flash,
        external_apps_ram: profile.apps_ram,
        device_name: slot.device_name,
        footer: USERLAND_HEADER_MAGIC,
    };
    let at = slot.userland_header;
    memory.write_bytes(at, &userland.encode())?;

    let vectors = VectorTable {
        initial_stack: profile.process_stack_start,
        start: (at + START_STUB_OFFSET) | 1,
        draw_string: (at + DRAW_STRING_STUB_OFFSET) | 1,
    };
    debug_assert_eq!(
        at + USERLAND_HEADER_SIZE as u32,
        at + TRAMPOLINE_TABLE_OFFSET - 8
    );
    memory.write_bytes(at + USERLAND_HEADER_SIZE as u32, &vectors.encode())?;
    memory.write_bytes(
        at + DRAW_STRING_STUB_OFFSET,
        &[SVC_DRAW_STRING, 0xdf, 0x70, 0x47],
    )?;
    memory.write_bytes(at + START_STUB_OFFSET, &[0xfe, 0xe7, 0x00, 0xbf])?;
    memory.write_bytes(at + EXIT_STUB_OFFSET, &[SVC_EXIT, 0xdf, 0xfe, 0xe7])?;
    let mut fcc = [0u8; FCC_ID_SIZE as usize];
    let id = profile.fcc_id.as_bytes();
    let n = id.len().min(fcc.len() - 1);
    fcc[..n].copy_from_slice(&id[..n]);
    memory.write_bytes(at + FCC_ID_OFFSET, &fcc)?;

    // Name area: erased (blank flash), then the name if there is one.
    let (name_start, name_end) = slot.device_name;
    memory.fill(name_start, name_end - name_start, 0xff)?;
    if !profile.device_name.is_empty() {
        let mut name = profile.device_name.clone().into_bytes();
        name.push(0);
        memory.write_bytes(name_start, &name)?;
    }
    Ok(())
}

/// Writes everything the OS leaves in memory after it boots: the two slots, the
/// `SlotInfo` (which designates the active slot) and an empty file system.
pub fn write_structures(memory: &mut Memory, profile: &FirmwareProfile) -> Result<(), MemoryError> {
    write_slot(memory, profile, &profile.slot_a)?;
    write_slot(memory, profile, &profile.slot_b)?;

    let active = profile.active();
    let info = SlotInfo::new(active.kernel_header, active.userland_header);
    let at = profile.slot_info_address();
    debug_assert_eq!(info.encode().len(), SLOT_INFO_SIZE);
    memory.write_bytes(at, &info.encode())?;

    // File system: a magic before the buffer, a magic after. The buffer is empty (the
    // first record has a size of 0); the rest of the object stays at zero.
    memory.write_u32(profile.storage_address, STORAGE_MAGIC)?;
    memory.write_u32(
        profile.storage_address + 4 + profile.storage_size,
        STORAGE_MAGIC,
    )?;
    Ok(())
}
