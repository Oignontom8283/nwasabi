//! Exception entry and return (context stack, `EXC_RETURN`).
//!
//! Used when a `svc` system call is not handled by the host (`SvcAction::Raise`): the
//! processor pushes its context, switches to "handler" mode and jumps to the exception vector.
//! This is the mechanism that the future "full firmware" mode will use.

use super::{Bus, Cpu, Stop, UsageFault};

/// Exception number of `SVCall`.
pub const EXC_SVCALL: u32 = 11;

/// Size of the stacked context: 8 integer words, plus 18 words if the floating-point context is active.
const FRAME_INTEGER: u32 = 0x20;
const FRAME_FLOAT: u32 = 0x48;
const CONTROL_SPSEL: u32 = 1 << 1;
const CONTROL_FPCA: u32 = 1 << 2;
/// xPSR bit that records that a padding word aligned the stack to 8 bytes.
const XPSR_ALIGN: u32 = 1 << 9;

impl Cpu {
    /// Pushes the context and jumps to the handler of exception `exception`. The instruction to
    /// return to is `regs.pc` (the next one).
    pub fn take_exception<B: Bus>(&mut self, bus: &mut B, exception: u32) -> Result<(), Stop> {
        // An exception clears the local exclusive monitor.
        self.exclusive = None;
        let float = self.control & CONTROL_FPCA != 0;
        let size = FRAME_INTEGER + if float { FRAME_FLOAT } else { 0 };
        let aligned_by_padding = self.regs.sp & 4 != 0;
        let frame = self.regs.sp.wrapping_sub(size) & !(if aligned_by_padding { 4 } else { 0 });

        let mut words = [0u32; 8];
        words[..4].copy_from_slice(&self.regs.r[..4]);
        words[4] = self.regs.r[12];
        words[5] = self.regs.lr;
        words[6] = self.regs.pc;
        words[7] = (self.regs.xpsr & !XPSR_ALIGN) | if aligned_by_padding { XPSR_ALIGN } else { 0 };
        for (i, w) in words.iter().enumerate() {
            bus.write32(frame + 4 * i as u32, *w)
                .map_err(Stop::BusFault)?;
        }
        if float {
            for i in 0..16 {
                bus.write32(frame + 0x20 + 4 * i, self.regs.s[i as usize])
                    .map_err(Stop::BusFault)?;
            }
            bus.write32(frame + 0x60, self.regs.fpscr)
                .map_err(Stop::BusFault)?;
        }

        // Exception return value: mode and stack we come from.
        let mut exc_return = if self.handler_mode {
            0xffff_fff1
        } else if self.control & CONTROL_SPSEL != 0 {
            0xffff_fffd
        } else {
            0xffff_fff9
        };
        if float {
            exc_return &= !0x10;
        }

        // The handler runs on the main stack.
        if !self.handler_mode && self.control & CONTROL_SPSEL != 0 {
            self.psp = frame;
            self.regs.sp = self.msp;
        } else {
            self.regs.sp = frame;
        }
        self.control &= !(CONTROL_SPSEL | CONTROL_FPCA);
        self.handler_mode = true;
        self.regs.lr = exc_return;
        self.regs.set_it_state(0);
        self.regs.xpsr = (self.regs.xpsr & !0x1ff) | exception;
        let vector = bus
            .read32(self.vtor.wrapping_add(4 * exception))
            .map_err(Stop::BusFault)?;
        self.regs.pc = vector & !1;
        Ok(())
    }

    /// Exception return: pops the context designated by the `EXC_RETURN` value.
    pub(super) fn exception_return<B: Bus>(
        &mut self,
        bus: &mut B,
        exc_return: u32,
    ) -> Result<(), Stop> {
        self.exclusive = None;
        let (to_handler, use_psp) = match exc_return & 0xf {
            0x1 => (true, false),
            0x9 => (false, false),
            0xd => (false, true),
            _ => {
                return Err(Stop::UsageFault {
                    pc: self.regs.pc,
                    kind: UsageFault::InvalidState,
                });
            }
        };
        let float = exc_return & 0x10 == 0;
        let frame = if use_psp { self.psp } else { self.regs.sp };
        let word = |bus: &mut B, i: u32| {
            bus.read32(frame.wrapping_add(4 * i))
                .map_err(Stop::BusFault)
        };
        let mut words = [0u32; 8];
        for (i, w) in words.iter_mut().enumerate() {
            *w = word(bus, i as u32)?;
        }
        if float {
            for i in 0..16 {
                self.regs.s[i as usize] = word(bus, 8 + i)?;
            }
            self.regs.fpscr = word(bus, 24)?;
        }
        let size = FRAME_INTEGER + if float { FRAME_FLOAT } else { 0 };
        let new_sp = frame.wrapping_add(size) + if words[7] & XPSR_ALIGN != 0 { 4 } else { 0 };

        self.regs.r[..4].copy_from_slice(&words[..4]);
        self.regs.r[12] = words[4];
        self.regs.lr = words[5];
        self.regs.pc = words[6] & !1;
        self.regs.xpsr = words[7] & !XPSR_ALIGN;

        if use_psp {
            self.msp = self.regs.sp;
            self.psp = new_sp;
            self.regs.sp = new_sp;
            self.control |= CONTROL_SPSEL;
        } else {
            self.regs.sp = new_sp;
            self.control &= !CONTROL_SPSEL;
        }
        if float {
            self.control |= CONTROL_FPCA;
        }
        self.handler_mode = to_handler;
        Ok(())
    }
}
