//! The architecture GDB sees: a Cortex-M, with its 17 registers (r0 to r12, sp, lr, pc, xpsr), described by the target's XML file.
//! `gdbstub_arch` has no M profile: this one is written here.

use std::num::NonZeroUsize;

use gdbstub::arch::{Arch, RegId, Registers};

use super::packets::TARGET_XML;

/// Number of registers, in the order of the `g` packet: r0 to r12, sp, lr, pc, xpsr.
pub(super) const REGISTER_COUNT: usize = 17;

pub(super) enum CortexM {}

impl Arch for CortexM {
    type Usize = u32;
    type Registers = CoreRegisters;
    type RegId = CoreRegister;
    /// The breakpoint "kind" given by GDB (the instruction size: 2 or 4) changes nothing here.
    type BreakpointKind = usize;

    fn target_description_xml() -> Option<&'static str> {
        Some(TARGET_XML)
    }
}

/// The core registers, in the order of the `g` packet.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct CoreRegisters(pub [u32; REGISTER_COUNT]);

impl Registers for CoreRegisters {
    type ProgramCounter = u32;

    fn pc(&self) -> u32 {
        self.0[15]
    }

    fn gdb_serialize(&self, mut write_byte: impl FnMut(Option<u8>)) {
        for value in self.0 {
            for byte in value.to_le_bytes() {
                write_byte(Some(byte));
            }
        }
    }

    fn gdb_deserialize(&mut self, bytes: &[u8]) -> Result<(), ()> {
        if bytes.len() < REGISTER_COUNT * 4 {
            return Err(());
        }
        for (register, chunk) in self.0.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *register = u32::from_le_bytes(*chunk);
        }
        Ok(())
    }
}

/// A register, by its number (0 to 16).
#[derive(Debug)]
pub(super) struct CoreRegister(pub usize);

impl RegId for CoreRegister {
    fn from_raw_id(id: usize) -> Option<(Self, Option<NonZeroUsize>)> {
        (id < REGISTER_COUNT).then(|| (Self(id), NonZeroUsize::new(4)))
    }
}
