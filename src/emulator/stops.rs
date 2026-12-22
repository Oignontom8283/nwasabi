//! What stops the application: faults, breakpoint conditions and the reason the execution gives control back.

use crate::cpu::{BusFault, UsageFault};
use crate::memory::WatchHit;

/// A fault that stops the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Bus(BusFault),
    /// An instruction that the emulator cannot (yet) execute.
    Unimplemented {
        pc: u32,
        halfword: u16,
    },
    UsageFault {
        pc: u32,
        kind: UsageFault,
    },
    /// Instruction `bkpt`.
    Breakpoint {
        imm8: u8,
    },
    /// `wfi` / `wfe`: nothing could wake the processor.
    WaitForInterrupt,
    /// System call unknown to the simulated kernel.
    UnknownSvc(u8),
}

/// Comparison of a breakpoint condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compare {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// At least one bit in common (`register & value != 0`).
    And,
}

impl Compare {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "&" => Self::And,
            _ => return None,
        })
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::And => "&",
        }
    }

    pub(super) fn test(self, left: u32, right: u32) -> bool {
        match self {
            Self::Eq => left == right,
            Self::Ne => left != right,
            Self::Lt => left < right,
            Self::Le => left <= right,
            Self::Gt => left > right,
            Self::Ge => left >= right,
            Self::And => left & right != 0,
        }
    }
}

/// The breakpoint only applies if a register satisfies this comparison (unsigned values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Condition {
    /// Register number: 0 to 12, 13 (sp), 14 (lr), 15 (pc).
    pub register: u8,
    pub compare: Compare,
    pub value: u32,
}

/// A breakpoint, possibly conditional.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Breakpoint {
    pub address: u32,
    pub condition: Option<Condition>,
}

/// Why [`Emulator::run`](super::Emulator::run) gave control back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStop {
    /// The frame is ready: the screen can be displayed.
    Frame,
    /// The application is sleeping (virtual time has already advanced).
    Sleep {
        ms: u32,
    },
    /// The application is waiting for a keyboard event; the host must let time pass or
    /// press a key before running again.
    WaitEvent {
        remaining_ms: Option<u32>,
    },
    /// `main` returned with this code.
    Exited(i32),
    /// The application asked for a restart.
    Reset,
    /// The user left the application with `Home`.
    HomePressed,
    /// The instruction budget is used up.
    Budget,
    /// A watchpoint "with stop" was hit (see `Memory::watch`).
    Watchpoint(WatchHit),
    /// Execution reached an instruction where the host set a breakpoint (not yet executed).
    Breakpoint {
        pc: u32,
    },
    Fault(Fault),
}
