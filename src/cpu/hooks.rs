use super::{Bus, Cpu};

/// What the processor does after a `svc` instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvcAction {
    /// The hook handled the call (the results are already in the registers): carry on.
    Handled,
    /// The hook handled the call and asks the processor to give control back to the host.
    HandledAndStop,
    /// The hook did not handle the call: the processor raises the SVCall exception itself.
    Raise,
}

/// Extension points that let the host react to what happens in the processor.
/// Each method has a default value: the host implements only what it needs.
pub trait Hooks {
    /// Called when a `svc #imm8` instruction runs. The bus lets the hook read and write the
    /// application memory (arguments passed by pointer).
    fn on_svc<B: Bus>(&mut self, _imm8: u8, _cpu: &mut Cpu, _bus: &mut B) -> SvcAction {
        SvcAction::Raise
    }
}
