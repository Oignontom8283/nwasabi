//! Representation of Thumb-2 instructions after decoding.
//!
//! The decoder turns the one or two halfwords of the instruction into an [`Instr`] value; another
//! module executes it. Separating the two makes it possible to test decoding alone and, later, to
//! keep the decoded instructions.

use super::alu::ShiftKind;

/// Register number (0 to 15; 13 = SP, 14 = LR, 15 = PC).
pub type Reg = u8;

/// Does the instruction update the flags N, Z, C, V?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagMode {
    /// Always (form with the `S` suffix of 32-bit instructions, `cmp`, `tst`...).
    Always,
    /// Never.
    Never,
    /// Only outside an `IT` block (16-bit forms like `adds r0, r1, r2`).
    OutsideIt,
}

/// Arithmetic and logic operations with two operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpOp {
    And,
    Eor,
    Sub,
    Rsb,
    Add,
    Adc,
    Sbc,
    Orr,
    Orn,
    Bic,
    Mov,
    Mvn,
    Tst,
    Teq,
    Cmp,
    Cmn,
}

impl DpOp {
    /// Does the operation store a result in `rd`? (not for `tst`, `teq`, `cmp`, `cmn`)
    pub fn writes_result(self) -> bool {
        !matches!(self, Self::Tst | Self::Teq | Self::Cmp | Self::Cmn)
    }
}

/// Second operand of a data-processing operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rhs {
    /// Constant; `carry` is the carry produced by the encoding of the constant (`None`: unchanged).
    Imm { value: u32, carry: Option<bool> },
    /// Register shifted by an immediate amount.
    Reg {
        rm: Reg,
        kind: ShiftKind,
        amount: u32,
    },
}

/// Amount of a shift: immediate or given by a register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShiftAmount {
    Imm(u32),
    Reg(Reg),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemSize {
    Byte,
    Half,
    Word,
}

/// When the base address is updated in a base + offset memory access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexMode {
    /// Address = base + offset, base unchanged.
    Offset,
    /// Address = base + offset, then base = address.
    PreIndex,
    /// Address = base, then base += offset.
    PostIndex,
}

/// How the address of a memory access is computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Addr {
    /// Base + signed constant.
    Imm {
        rn: Reg,
        offset: i32,
        mode: IndexMode,
    },
    /// Base + register shifted left by `shift` bits.
    Reg { rn: Reg, rm: Reg, shift: u8 },
    /// PC (aligned to 4) + signed constant.
    Literal { offset: i32 },
}

/// Byte or halfword extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtKind {
    Sxtb,
    Sxth,
    Uxtb,
    Uxth,
    Sxtb16,
    Uxtb16,
}

/// What is done with each lane of a parallel operation: signed arithmetic (`s`), signed saturating (`q`), signed
/// halving (`sh`), unsigned (`u`), unsigned saturating (`uq`), unsigned halving (`uh`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelPrefix {
    S,
    Q,
    Sh,
    U,
    Uq,
    Uh,
}

/// The lanes of a parallel operation: two halfwords (`add16`, `sub16`, `asx`, `sax`) or four bytes (`add8`, `sub8`).
/// `asx` subtracts in the low lane and adds in the high one, with the halfwords of the second operand swapped; `sax` is the reverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParallelKind {
    Add16,
    Asx,
    Sax,
    Sub16,
    Add8,
    Sub8,
}

/// Arithmetic operations on several small values at once (32-bit SIMD): `sadd16`, `uqsub8`, `shasx`...
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParallelOp {
    pub prefix: ParallelPrefix,
    pub kind: ParallelKind,
}

/// Saturating additions and subtractions on 32 bits: `qadd`, `qsub`, `qdadd`, `qdsub`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaturatingKind {
    Add,
    Sub,
    DoubleAdd,
    DoubleSub,
}

/// Byte reorderings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevKind {
    Rev,
    Rev16,
    Revsh,
}

/// Special registers accessible with `mrs`/`msr` (number `SYSm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SysReg(pub u8);

/// Floating-point register transfer instructions (see the `fpu` module).
pub use super::fpu::FpInstr;

/// The exclusive access instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusiveOp {
    Ldrex,
    Ldrexb,
    Ldrexh,
    Strex,
    Strexb,
    Strexh,
}

impl ExclusiveOp {
    /// True for conditional writes.
    pub fn is_store(self) -> bool {
        matches!(self, Self::Strex | Self::Strexb | Self::Strexh)
    }

    /// Number of bytes accessed.
    pub fn bytes(self) -> u32 {
        match self {
            Self::Ldrex | Self::Strex => 4,
            Self::Ldrexh | Self::Strexh => 2,
            Self::Ldrexb | Self::Strexb => 1,
        }
    }
}

/// A decoded instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instr {
    /// Arithmetic or logic operation.
    Dp {
        op: DpOp,
        rd: Reg,
        rn: Reg,
        rhs: Rhs,
        flags: FlagMode,
    },
    /// Shift or rotation of a register (`mov`, `lsl`, `lsr`, `asr`, `ror`, `rrx`).
    Shift {
        kind: ShiftKind,
        rd: Reg,
        value: Reg,
        amount: ShiftAmount,
        flags: FlagMode,
    },
    Movw {
        rd: Reg,
        imm: u16,
    },
    Movt {
        rd: Reg,
        imm: u16,
    },
    /// `addw`/`subw`: base + 12-bit constant, without modifying the flags.
    AddSubImm12 {
        rd: Reg,
        rn: Reg,
        imm: u32,
        sub: bool,
    },
    /// `adr`: PC-relative address (aligned to 4).
    Adr {
        rd: Reg,
        offset: i32,
    },

    Mul {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        flags: FlagMode,
    },
    Mla {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Reg,
    },
    Mls {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Reg,
    },
    /// 32×32 → 64-bit multiplication, possibly with accumulation.
    MulLong {
        signed: bool,
        accumulate: bool,
        rdlo: Reg,
        rdhi: Reg,
        rn: Reg,
        rm: Reg,
    },
    Umaal {
        rdlo: Reg,
        rdhi: Reg,
        rn: Reg,
        rm: Reg,
    },
    Div {
        signed: bool,
        rd: Reg,
        rn: Reg,
        rm: Reg,
    },
    /// `smulxy` / `smlaxy`: product of two signed halfwords.
    Smul16 {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Option<Reg>,
        n_high: bool,
        m_high: bool,
    },
    /// `smmul` / `smmla` / `smmls`: high word of the signed 32×32 product (`subtract`: `ra` minus the product).
    Smmul {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Option<Reg>,
        round: bool,
        subtract: bool,
    },
    /// `qadd`, `qsub`, `qdadd`, `qdsub`: `rd = sat(rm ± rn)`, with `rn` doubled (and saturated) for the `d` forms.
    Saturating {
        kind: SaturatingKind,
        rd: Reg,
        rm: Reg,
        rn: Reg,
    },
    /// `smuad`, `smusd`, `smlad`, `smlsd` (and their `x` forms): sum or difference of the two halfword products.
    Dual16 {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Option<Reg>,
        subtract: bool,
        exchange: bool,
    },
    /// `smulwb`, `smulwt`, `smlawb`, `smlawt`: 32 bits × halfword, high 16 bits of the 48-bit product.
    Smulw {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Option<Reg>,
        m_high: bool,
    },
    /// `smlalbb`, `smlalbt`, `smlaltb`, `smlaltt`: halfword product added to a 64-bit total.
    Smlalxy {
        rdlo: Reg,
        rdhi: Reg,
        rn: Reg,
        rm: Reg,
        n_high: bool,
        m_high: bool,
    },
    /// `smlald`, `smlsld` (and their `x` forms): like `Dual16`, with a 64-bit total.
    Dual16Long {
        rdlo: Reg,
        rdhi: Reg,
        rn: Reg,
        rm: Reg,
        subtract: bool,
        exchange: bool,
    },
    /// `usad8`, `usada8`: sum of the absolute differences of the four bytes.
    Usad8 {
        rd: Reg,
        rn: Reg,
        rm: Reg,
        ra: Option<Reg>,
    },
    /// `ssat16`, `usat16`: saturation of each of the two halfwords to `bits` bits.
    Sat16 {
        signed: bool,
        rd: Reg,
        rn: Reg,
        bits: u8,
    },

    /// `bfi` (insert); `rn` set to `None`: `bfc` (clear).
    Bfi {
        rd: Reg,
        rn: Option<Reg>,
        lsb: u8,
        width: u8,
    },
    /// `ubfx` / `sbfx`.
    Bfx {
        signed: bool,
        rd: Reg,
        rn: Reg,
        lsb: u8,
        width: u8,
    },
    /// `ssat` / `usat`: saturation to `bits` bits after a shift.
    Sat {
        signed: bool,
        rd: Reg,
        rn: Reg,
        bits: u8,
        kind: ShiftKind,
        amount: u32,
    },
    Clz {
        rd: Reg,
        rm: Reg,
    },
    Rbit {
        rd: Reg,
        rm: Reg,
    },
    Rev {
        kind: RevKind,
        rd: Reg,
        rm: Reg,
    },
    /// `uxtb`, `sxth`, `uxtab`...; `rn` present for the forms with addition.
    Extend {
        kind: ExtKind,
        rd: Reg,
        rm: Reg,
        rotate: u8,
        rn: Option<Reg>,
    },
    Parallel {
        op: ParallelOp,
        rd: Reg,
        rn: Reg,
        rm: Reg,
    },
    Sel {
        rd: Reg,
        rn: Reg,
        rm: Reg,
    },
    /// `pkhbt` / `pkhtb`.
    Pkh {
        top_bottom: bool,
        rd: Reg,
        rn: Reg,
        rm: Reg,
        amount: u32,
    },

    B {
        offset: i32,
    },
    BCond {
        cond: u8,
        offset: i32,
    },
    Bl {
        offset: i32,
    },
    Bx {
        rm: Reg,
    },
    Blx {
        rm: Reg,
    },
    Cbz {
        rn: Reg,
        offset: u32,
        nonzero: bool,
    },
    /// `tbb` / `tbh`: table branch.
    TableBranch {
        half: bool,
        rn: Reg,
        rm: Reg,
    },

    Load {
        size: MemSize,
        signed: bool,
        rt: Reg,
        addr: Addr,
    },
    Store {
        size: MemSize,
        rt: Reg,
        addr: Addr,
    },
    Ldrd {
        rt: Reg,
        rt2: Reg,
        rn: Reg,
        offset: i32,
        mode: IndexMode,
    },
    Strd {
        rt: Reg,
        rt2: Reg,
        rn: Reg,
        offset: i32,
        mode: IndexMode,
    },
    /// `ldm`, `ldmia`, `ldmdb`, `pop`.
    Ldm {
        rn: Reg,
        regs: u16,
        writeback: bool,
        decrement_before: bool,
    },
    /// `stm`, `stmia`, `stmdb`, `push`.
    Stm {
        rn: Reg,
        regs: u16,
        writeback: bool,
        decrement_before: bool,
    },

    /// `it`: starts a conditional block.
    It {
        firstcond: u8,
        mask: u8,
    },
    Nop,
    Wfi,
    Wfe,
    Svc {
        imm: u8,
    },
    Bkpt {
        imm: u8,
    },
    Udf {
        imm: u16,
    },
    Mrs {
        rd: Reg,
        sysreg: SysReg,
    },
    /// `mask`: bits 11-10 of the second halfword (for APSR: bit 1 = N Z C V Q, bit 0 = GE).
    Msr {
        rn: Reg,
        sysreg: SysReg,
        mask: u8,
    },
    /// `cpsid` / `cpsie`.
    Cps {
        disable: bool,
        i: bool,
        f: bool,
    },
    /// `dsb` (`kind` 4), `dmb` (5) or `isb` (6), with their option: no effect on a single emulated core processor.
    Barrier {
        kind: u8,
        option: u8,
    },
    /// `clrex`: clears the local exclusive monitor.
    Clrex,
    /// `ldrex`, `ldrexb`, `ldrexh`, `strex`, `strexb`, `strexh`.
    Exclusive {
        op: ExclusiveOp,
        /// Register transferred.
        rt: Reg,
        /// Register that receives the status of a write (0: done, 1: refused); unused for a load.
        rd: Reg,
        rn: Reg,
        /// Offset, in bytes, added to `rn`.
        offset: u32,
    },
    /// Floating-point instruction.
    Fp(FpInstr),
}
