//! ARM Cortex-M7 processor (ARMv7E-M, Thumb-2, FPv5-D16 single-precision floating point).
//!
//! This module must never depend on the rest of nwasabi (no `crate::` path, checked by
//! `tests/cpu_independence.rs`) nor on external crates, so that it can become a standalone
//! crate. It contains nothing specific to NumWorks: no memory map, no system calls.
//! Everything it needs from the outside goes through the [`Bus`] and [`Hooks`] traits.

pub mod alu;
mod bus;
mod cache;
mod decode;
mod disasm;
mod exception;
mod exec;
mod fpu;
mod fpu_double;
mod hooks;
mod instr;
mod regs;

pub use bus::{Bus, BusFault, FaultKind, Width};
pub use decode::{decode16, decode32, is_32bit};
pub use disasm::{Line, disassemble};
pub use hooks::{Hooks, SvcAction};
pub use instr::Instr;
pub use regs::Registers;

/// Why the processor raises a usage fault (`UsageFault`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageFault {
    /// Instruction that the processor cannot execute (`udf`).
    UndefinedInstruction,
    /// Branch to an address in ARM mode (bit 0 clear): a Cortex-M only runs Thumb.
    InvalidState,
    /// Forbidden unaligned access (`ldm`, `stm`, `ldrd`, `strd`).
    Unaligned,
}

/// Why execution gave control back to the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The instruction or cycle budget given by the host is used up.
    Budget,
    /// A hook asked to stop (for example the program is finished or waits for an input).
    Requested,
    /// An invalid memory access.
    BusFault(BusFault),
    /// An instruction that the emulator does not (yet) handle: its address and its first halfword.
    Unimplemented { pc: u32, halfword: u16 },
    /// Usage fault at address `pc`.
    UsageFault { pc: u32, kind: UsageFault },
    /// `bkpt` instruction.
    Breakpoint { imm8: u8 },
    /// `wfi` or `wfe` instruction: the processor waits for an event.
    WaitForInterrupt,
}

/// The complete state of the processor.
#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub regs: Registers,
    /// Cycles elapsed since creation, according to a simple timing model (one per instruction).
    pub cycles: u64,
    /// Main stack and process stack, when they are not the active stack (`regs.sp`).
    pub msp: u32,
    pub psp: u32,
    /// `CONTROL` register: bit 0 `nPRIV`, bit 1 `SPSEL` (process stack), bit 2 `FPCA`.
    pub control: u32,
    /// True while an exception is being handled.
    pub handler_mode: bool,
    /// Address of the exception vector table.
    pub vtor: u32,
    pub primask: bool,
    pub faultmask: bool,
    pub basepri: u8,
    /// Address tracked by the local exclusive monitor (set by `ldrex`, read by `strex`).
    pub exclusive: Option<u32>,
    /// Address of the last instruction whose memory access was refused (`pc` has already moved to the next one).
    pub fault_pc: u32,
    /// Already decoded instructions (see `cache`).
    cache: cache::DecodeCache,
}

impl Cpu {
    pub fn new() -> Self {
        let mut cpu = Self::default();
        // The "Thumb" bit of xPSR is always 1 on a Cortex-M.
        cpu.regs.xpsr = regs::XPSR_T;
        cpu
    }
}

#[cfg(test)]
mod proptests;
#[cfg(test)]
mod tests;
