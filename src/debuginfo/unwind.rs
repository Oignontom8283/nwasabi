//! Stack unwinding with the call frame tables of `.debug_frame` (CFI): exact frames, no guessing.

use gimli::{
    BaseAddresses, CfaRule, DebugFrame, EndianSlice, LittleEndian, RegisterRule, UnwindContext,
    UnwindSection,
};

use super::DebugInfo;

/// A frame of the call stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// Address of the instruction: the current instruction for frame 0, the return address for the others.
    pub pc: u32,
    /// Registers r0 to r15 in this frame (those the called function did not save are not known: their value is kept).
    pub regs: [u32; 16],
    /// Stack address at function entry (the CFA), if the tables give it.
    pub cfa: Option<u32>,
}

impl DebugInfo {
    /// The stack address at the entry of the function of `pc`, with the registers `regs` of this frame.
    pub fn cfa_at(&self, regs: &[u32; 16], pc: u32, is_return_address: bool) -> Option<u32> {
        self.unwind_row(regs, pc, is_return_address)
            .map(|(cfa, _)| cfa)
    }

    /// The frame calling `regs` (which runs `pc`): its registers and its CFA. `None` at the top of the stack or without tables.
    pub fn caller(
        &self,
        regs: &[u32; 16],
        pc: u32,
        is_return_address: bool,
        read: &mut dyn FnMut(u32, usize) -> Option<Vec<u8>>,
    ) -> Option<[u32; 16]> {
        let (cfa, rules) = self.unwind_row(regs, pc, is_return_address)?;
        let mut out = *regs;
        for (reg, rule) in rules {
            let index = usize::from(reg);
            if index >= 16 {
                continue;
            }
            match rule {
                Rule::Undefined => {
                    // `lr` undefined: this is the top of the stack.
                    if index == 14 {
                        return None;
                    }
                }
                Rule::Same => {}
                Rule::Offset(n) => {
                    let bytes = read(cfa.wrapping_add(n as u32), 4)?;
                    out[index] = u32::from_le_bytes(bytes.try_into().ok()?);
                }
                Rule::ValOffset(n) => out[index] = cfa.wrapping_add(n as u32),
                Rule::Register(r) => out[index] = *regs.get(usize::from(r))?,
            }
        }
        out[13] = cfa;
        // The return address is in lr; a function without a rule for lr keeps it (leaf).
        out[15] = out[14] & !1;
        Some(out)
    }

    fn unwind_row(
        &self,
        regs: &[u32; 16],
        pc: u32,
        is_return_address: bool,
    ) -> Option<(u32, Vec<(u16, Rule)>)> {
        let data = self.frame_section()?;
        let mut section = DebugFrame::new(data, LittleEndian);
        section.set_address_size(4);
        let section: DebugFrame<EndianSlice<'_, LittleEndian>> = section;
        let bases = BaseAddresses::default();
        let mut ctx = UnwindContext::new();
        // For a calling frame, `pc` is the address that follows the call: the function is that of the previous instruction.
        let lookup = if is_return_address {
            pc.wrapping_sub(1)
        } else {
            pc
        };
        let row = section
            .unwind_info_for_address(
                &bases,
                &mut ctx,
                u64::from(lookup),
                DebugFrame::cie_from_offset,
            )
            .ok()?;
        let cfa = match row.cfa() {
            CfaRule::RegisterAndOffset { register, offset } => regs
                .get(usize::from(register.0))?
                .wrapping_add(*offset as u32),
            CfaRule::Expression(_) => return None,
        };
        let mut rules = Vec::new();
        for r in 0..16u16 {
            let rule = match row.register(gimli::Register(r)) {
                None => continue,
                Some(RegisterRule::Undefined) => Rule::Undefined,
                Some(RegisterRule::SameValue) => Rule::Same,
                Some(RegisterRule::Offset(n)) => Rule::Offset(n),
                Some(RegisterRule::ValOffset(n)) => Rule::ValOffset(n),
                Some(RegisterRule::Register(other)) => Rule::Register(other.0),
                Some(_) => continue,
            };
            rules.push((r, rule));
        }
        Some((cfa, rules))
    }

    /// The call stack from `regs` (frame 0: the current instruction), at most `max` frames.
    pub fn unwind(
        &self,
        regs: &[u32; 16],
        max: usize,
        read: &mut dyn FnMut(u32, usize) -> Option<Vec<u8>>,
    ) -> Vec<Frame> {
        let mut frames = Vec::new();
        let mut regs = *regs;
        let mut is_return = false;
        while frames.len() < max {
            let pc = regs[15];
            let cfa = self.cfa_at(&regs, pc, is_return);
            frames.push(Frame { pc, regs, cfa });
            let next = match self.caller(&regs, pc, is_return, read) {
                Some(next) => next,
                // Code the compiler did not describe (the `eadk` functions, written by hand) is a leaf:
                // the return address is in lr, the stack has not moved. Only the first frame can rely on this.
                None if frames.len() == 1
                    && self.function_at(pc).is_none()
                    && regs[14] & 1 == 1 =>
                {
                    let mut next = regs;
                    next[15] = regs[14] & !1;
                    next
                }
                None => break,
            };
            // No progress (same stack or address): stop.
            if next[15] == 0 || (next[13] == regs[13] && next[15] == regs[15]) {
                break;
            }
            regs = next;
            is_return = true;
        }
        frames
    }
}

enum Rule {
    Undefined,
    Same,
    Offset(i64),
    ValOffset(i64),
    Register(u16),
}
