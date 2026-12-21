//! Processor tests on small programs written as instruction codes.

use super::*;

/// Flat 64 KiB memory starting at address 0, to run small programs.
pub(super) struct Flat(Vec<u8>);

impl Flat {
    fn new() -> Self {
        Self(vec![0; 0x10000])
    }

    fn with_halfwords(code: &[u16]) -> Self {
        let mut m = Self::new();
        for (i, hw) in code.iter().enumerate() {
            m.0[0x100 + 2 * i..0x102 + 2 * i].copy_from_slice(&hw.to_le_bytes());
        }
        m
    }

    fn fault(address: u32, write: bool, width: Width) -> BusFault {
        BusFault {
            address,
            write,
            width,
            kind: FaultKind::Unmapped,
        }
    }

    fn get(&self, address: u32, n: usize, write: bool, width: Width) -> Result<&[u8], BusFault> {
        self.0
            .get(address as usize..address as usize + n)
            .ok_or(Self::fault(address, write, width))
    }

    fn put(&mut self, address: u32, bytes: &[u8], width: Width) -> Result<(), BusFault> {
        let end = address as usize + bytes.len();
        self.0
            .get_mut(address as usize..end)
            .ok_or(Self::fault(address, true, width))?
            .copy_from_slice(bytes);
        Ok(())
    }
}

impl Bus for Flat {
    fn read8(&mut self, a: u32) -> Result<u8, BusFault> {
        Ok(self.get(a, 1, false, Width::U8)?[0])
    }
    fn read16(&mut self, a: u32) -> Result<u16, BusFault> {
        let b = self.get(a, 2, false, Width::U16)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn read32(&mut self, a: u32) -> Result<u32, BusFault> {
        let b = self.get(a, 4, false, Width::U32)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn write8(&mut self, a: u32, v: u8) -> Result<(), BusFault> {
        self.put(a, &[v], Width::U8)
    }
    fn write16(&mut self, a: u32, v: u16) -> Result<(), BusFault> {
        self.put(a, &v.to_le_bytes(), Width::U16)
    }
    fn write32(&mut self, a: u32, v: u32) -> Result<(), BusFault> {
        self.put(a, &v.to_le_bytes(), Width::U32)
    }
}

/// Hooks that record the `svc` calls and give control back after each one.
#[derive(Default)]
struct RecordingHooks {
    svcs: Vec<u8>,
}

impl Hooks for RecordingHooks {
    fn on_svc<B: Bus>(&mut self, imm8: u8, _cpu: &mut Cpu, _bus: &mut B) -> SvcAction {
        self.svcs.push(imm8);
        SvcAction::HandledAndStop
    }
}

const START: u32 = 0x100;

/// Runs `count` instructions of the program and returns the processor.
pub(super) fn run(code: &[u16], setup: impl FnOnce(&mut Cpu), count: u64) -> (Cpu, Flat, Stop) {
    let mut bus = Flat::with_halfwords(code);
    let mut cpu = Cpu::new();
    cpu.regs.pc = START;
    cpu.regs.sp = 0x8000;
    setup(&mut cpu);
    let stop = cpu.run(&mut bus, &mut (), count);
    (cpu, bus, stop)
}

impl Hooks for () {}

#[test]
fn small_arithmetic_program() {
    // movs r0, #6 ; movs r1, #7 ; muls r0, r1, r0
    let (cpu, _, stop) = run(&[0x2006, 0x2107, 0x4348], |_| {}, 3);
    assert_eq!(stop, Stop::Budget);
    assert_eq!(cpu.regs.r[0], 42);
    assert_eq!(cpu.regs.pc, START + 6);
}

#[test]
fn adds_sets_flags_outside_an_it_block() {
    // movs r0, #0xff ; adds r0, #1 ; (0xff + 1 = 0x100, no carry on 32 bits)
    let (cpu, ..) = run(&[0x20ff, 0x3001], |_| {}, 2);
    assert_eq!(cpu.regs.r[0], 0x100);
    assert!(!cpu.regs.z() && !cpu.regs.c());
    // subs r0, r0, r0 -> 0, Z and C set.
    let (cpu, ..) = run(&[0x1a00], |c| c.regs.r[0] = 5, 1);
    assert!(cpu.regs.z() && cpu.regs.c() && !cpu.regs.n());
}

#[test]
fn it_block_runs_the_instructions_whose_condition_holds() {
    // cmp r0, #0 ; ite eq ; moveq r1, #5 ; movne r1, #9
    let program = [0x2800, 0xbf0c, 0x2105, 0x2109];
    let (cpu, ..) = run(&program, |c| c.regs.r[0] = 0, 4);
    assert_eq!(cpu.regs.r[1], 5);
    let (cpu, ..) = run(&program, |c| c.regs.r[0] = 1, 4);
    assert_eq!(cpu.regs.r[1], 9);
    // Outside the block, `movs` updates the flags; inside it, it does not (here Z stays the one from cmp).
    let (cpu, ..) = run(&program, |c| c.regs.r[0] = 0, 3);
    assert!(
        cpu.regs.z(),
        "Z from cmp r0,#0 kept: movs inside the IT does not touch the flags"
    );
    // `ite eq` was 0b0000_1100; after the first instruction ("then"), the "else" remains.
    assert_eq!(cpu.regs.it_state(), 0b0001_1000);
}

#[test]
fn bl_and_bx_lr_form_a_call() {
    // 0x100: bl +4 (to 0x108) ; 0x104: movs r2, #1 ; 0x106: b . ; 0x108: movs r3, #7 ; 0x10a: bx lr
    // bl offset: target = 0x108 = pc4 (0x104) + 4 → offset 4 : hw1 = f000, hw2 = f802.
    let program = [0xf000, 0xf802, 0x2201, 0xe7fe, 0x2307, 0x4770];
    let (cpu, ..) = run(&program, |_| {}, 4);
    assert_eq!(cpu.regs.r[3], 7);
    assert_eq!(cpu.regs.r[2], 1);
    assert_eq!(cpu.regs.lr, (START + 4) | 1);
}

#[test]
fn push_and_pop_save_and_restore_registers() {
    // push {r4, lr} ; movs r4, #9 ; pop {r4, pc}
    let program = [0xb510, 0x2409, 0xbd10];
    let (cpu, bus, _) = run(
        &program,
        |c| {
            c.regs.r[4] = 0x1234;
            c.regs.lr = 0x201;
        },
        2,
    );
    assert_eq!(cpu.regs.sp, 0x8000 - 8);
    assert_eq!(cpu.regs.r[4], 9);
    assert_eq!(
        u32::from_le_bytes(bus.0[0x7ff8..0x7ffc].try_into().unwrap()),
        0x1234
    );
    // After the pop: r4 restored and pc = lr (bit 0 ignored).
    let (cpu, ..) = run(
        &program,
        |c| {
            c.regs.r[4] = 0x1234;
            c.regs.lr = 0x201;
        },
        3,
    );
    assert_eq!(
        (cpu.regs.r[4], cpu.regs.pc, cpu.regs.sp),
        (0x1234, 0x200, 0x8000)
    );
}

#[test]
fn pc_relative_load_reads_the_literal_pool() {
    // ldr r0, [pc, #0] : reads at Align(pc + 4, 4) + 0.
    let mut bus = Flat::with_halfwords(&[0x4800]);
    bus.0[0x104..0x108].copy_from_slice(&0xcafe_f00du32.to_le_bytes());
    let mut cpu = Cpu::new();
    cpu.regs.pc = START;
    cpu.step(&mut bus, &mut ()).unwrap();
    assert_eq!(cpu.regs.r[0], 0xcafe_f00d);
}

#[test]
fn thumb2_movw_movt_build_a_constant() {
    // movw r3, #0xabcd ; movt r3, #0x1234 (values from the GNU assembler)
    let (cpu, ..) = run(&[0xf64a, 0x33cd, 0xf2c1, 0x2334], |_| {}, 2);
    assert_eq!(cpu.regs.r[3], 0x1234_abcd);
    assert_eq!(cpu.regs.pc, START + 8);
}

#[test]
fn thirty_two_bit_bl_reaches_its_target() {
    // bl to 0x3026 from 0x100 : offset = 0x3026 - 0x104 = 0x2f22 ; encoding computed by hand
    // by the GNU assembler for the same relative offset (see relocation tests).
    let offset = 0x3026i32 - 0x104;
    let (hw1, hw2) = bl_encoding(offset);
    let (cpu, ..) = run(&[hw1, hw2], |_| {}, 1);
    assert_eq!(cpu.regs.pc, 0x3026);
    assert_eq!(cpu.regs.lr, (START + 4) | 1);
}

/// Encoding of `bl` for a given offset (fields S, J1, J2, imm10, imm11).
fn bl_encoding(offset: i32) -> (u16, u16) {
    let v = offset as u32;
    let s = (v >> 24) & 1;
    let (i1, i2) = ((v >> 23) & 1, (v >> 22) & 1);
    let (j1, j2) = (!(i1 ^ s) & 1, !(i2 ^ s) & 1);
    let hw1 = 0xf000 | (s << 10) | ((v >> 12) & 0x3ff);
    let hw2 = 0xd000 | (j1 << 13) | (j2 << 11) | ((v >> 1) & 0x7ff);
    (hw1 as u16, hw2 as u16)
}

#[test]
fn svc_is_given_to_the_hooks() {
    // svc #0x2a
    let mut bus = Flat::with_halfwords(&[0xdf2a, 0x2001]);
    let mut cpu = Cpu::new();
    cpu.regs.pc = START;
    let mut hooks = RecordingHooks::default();
    assert_eq!(cpu.step(&mut bus, &mut hooks), Err(Stop::Requested));
    assert_eq!(hooks.svcs, [0x2a]);
    // The next instruction is the one after the svc.
    assert_eq!(cpu.regs.pc, START + 2);
}

#[test]
fn unknown_encodings_stop_with_their_address() {
    // 0xe800 0x0000 : srs/rfe, not handled.
    let (_, _, stop) = run(&[0xe800, 0x0000], |_| {}, 1);
    assert_eq!(
        stop,
        Stop::Unimplemented {
            pc: START,
            halfword: 0xe800
        }
    );
    // A udf raises a UsageFault.
    let (_, _, stop) = run(&[0xde00], |_| {}, 1);
    assert_eq!(
        stop,
        Stop::UsageFault {
            pc: START,
            kind: UsageFault::UndefinedInstruction
        }
    );
}

#[test]
fn bus_faults_stop_the_processor() {
    // ldr r0, [r1] with r1 outside memory.
    let (_, _, stop) = run(&[0x6808], |c| c.regs.r[1] = 0x4000_0000, 1);
    assert!(matches!(stop, Stop::BusFault(f) if f.address == 0x4000_0000 && !f.write));
}

#[test]
fn bx_to_an_even_address_is_an_invalid_state() {
    let (_, _, stop) = run(&[0x4708], |c| c.regs.r[1] = 0x200, 1);
    assert_eq!(
        stop,
        Stop::UsageFault {
            pc: START,
            kind: UsageFault::InvalidState
        }
    );
}

/// Hooks that let the processor raise the exception (default behaviour).
struct Raise;
impl Hooks for Raise {}

#[test]
fn svc_raised_as_an_exception_stacks_the_context_and_returns() {
    // Vector table at 0x0: SVCall (no. 11) -> handler at 0x300 (Thumb).
    // 0x100: svc #1 ; 0x102: movs r5, #5
    // 0x300: movs r6, #6 ; 0x302: bx lr
    let mut bus = Flat::with_halfwords(&[0xdf01, 0x2505]);
    bus.0[44..48].copy_from_slice(&0x301u32.to_le_bytes());
    bus.0[0x300..0x304].copy_from_slice(&[0x06, 0x26, 0x70, 0x47]);
    let mut cpu = Cpu::new();
    cpu.regs.pc = START;
    cpu.regs.sp = 0x8000;
    cpu.msp = 0x8000;
    cpu.regs.r[0] = 0x11;
    cpu.regs.r[12] = 0x22;
    cpu.regs.lr = 0x1235;
    cpu.step(&mut bus, &mut Raise).unwrap(); // svc: exception entry
    assert!(cpu.handler_mode);
    assert_eq!(cpu.regs.pc, 0x300);
    assert_eq!(cpu.regs.sp, 0x8000 - 0x20);
    assert_eq!(cpu.regs.lr, 0xffff_fff9);
    assert_eq!(cpu.regs.ipsr(), 11);
    // Stacked context: r0, r1, r2, r3, r12, lr, return address, xPSR.
    let word = |bus: &Flat, i: usize| {
        u32::from_le_bytes(bus.0[0x7fe0 + 4 * i..0x7fe4 + 4 * i].try_into().unwrap())
    };
    assert_eq!(
        (word(&bus, 0), word(&bus, 4), word(&bus, 5), word(&bus, 6)),
        (0x11, 0x22, 0x1235, 0x102)
    );
    cpu.step(&mut bus, &mut Raise).unwrap(); // movs r6, #6
    cpu.step(&mut bus, &mut Raise).unwrap(); // bx lr: exception return
    assert!(!cpu.handler_mode);
    assert_eq!(
        (cpu.regs.pc, cpu.regs.sp, cpu.regs.lr, cpu.regs.r[0]),
        (0x102, 0x8000, 0x1235, 0x11)
    );
    assert_eq!(cpu.regs.r[6], 6);
    cpu.step(&mut bus, &mut Raise).unwrap(); // movs r5, #5
    assert_eq!(cpu.regs.r[5], 5);
}

#[test]
fn exception_entry_aligns_the_stack_on_eight_bytes() {
    let mut bus = Flat::with_halfwords(&[0xdf01]);
    bus.0[44..48].copy_from_slice(&0x301u32.to_le_bytes());
    bus.0[0x300..0x302].copy_from_slice(&[0x70, 0x47]);
    let mut cpu = Cpu::new();
    cpu.regs.pc = START;
    cpu.regs.sp = 0x8004; // not aligned to 8
    cpu.msp = 0x8004;
    cpu.regs.lr = 0x1235;
    cpu.step(&mut bus, &mut Raise).unwrap();
    assert_eq!(cpu.regs.sp & 7, 0);
    cpu.step(&mut bus, &mut Raise).unwrap(); // bx lr
    assert_eq!(cpu.regs.sp, 0x8004, "the padding word is removed on return");
}

// --- Exclusive accesses -------------------------------------------------------------------------------

/// A flat bus that refuses exclusive accesses, like the shareable SRAM of the calculator.
struct Refusing(Flat);

impl Bus for Refusing {
    fn read8(&mut self, a: u32) -> Result<u8, BusFault> {
        self.0.read8(a)
    }
    fn read16(&mut self, a: u32) -> Result<u16, BusFault> {
        self.0.read16(a)
    }
    fn read32(&mut self, a: u32) -> Result<u32, BusFault> {
        self.0.read32(a)
    }
    fn write8(&mut self, a: u32, v: u8) -> Result<(), BusFault> {
        self.0.write8(a, v)
    }
    fn write16(&mut self, a: u32, v: u16) -> Result<(), BusFault> {
        self.0.write16(a, v)
    }
    fn write32(&mut self, a: u32, v: u32) -> Result<(), BusFault> {
        self.0.write32(a, v)
    }
    fn check_exclusive(&mut self, address: u32, write: bool, width: Width) -> Result<(), BusFault> {
        Err(BusFault {
            address,
            write,
            width,
            kind: FaultKind::ExclusiveUnsupported,
        })
    }
}

const DATA: u32 = 0x2000;

#[test]
fn exclusive_instructions_are_decoded() {
    use super::instr::ExclusiveOp::*;
    let exclusive = |hw1, hw2| match decode32(hw1, hw2) {
        Some(Instr::Exclusive {
            op,
            rt,
            rd,
            rn,
            offset,
        }) => (op, rt, rd, rn, offset),
        other => panic!("{hw1:#06x} {hw2:#06x} : {other:?}"),
    };
    // ldrex r0, [r1, #4] ; strex r2, r0, [r1, #4] ; ldrexb r0, [r1] ; ldrexh r0, [r1] ;
    // strexb r2, r0, [r1] ; strexh r2, r0, [r1]
    assert_eq!(exclusive(0xe851, 0x0f01), (Ldrex, 0, 0, 1, 4));
    assert_eq!(exclusive(0xe841, 0x0201), (Strex, 0, 2, 1, 4));
    assert_eq!(exclusive(0xe8d1, 0x0f4f), (Ldrexb, 0, 0, 1, 0));
    assert_eq!(exclusive(0xe8d1, 0x0f5f), (Ldrexh, 0, 0, 1, 0));
    assert_eq!(exclusive(0xe8c1, 0x0f42), (Strexb, 0, 2, 1, 0));
    assert_eq!(exclusive(0xe8c1, 0x0f52), (Strexh, 0, 2, 1, 0));
    assert_eq!(decode32(0xf3bf, 0x8f2f), Some(Instr::Clrex));
    // The neighbours are not mistaken for exclusive accesses: `tbb` and `ldrd`.
    assert!(matches!(
        decode32(0xe8d1, 0xf000),
        Some(Instr::TableBranch { .. })
    ));
}

/// ldrex r0, [r1] ; strex r2, r3, [r1] (r1 = DATA)
const LDREX_STREX: [u16; 4] = [0xe851, 0x0f00, 0xe841, 0x3200];

fn run_exclusive(code: &[u16], count: u64) -> (Cpu, Flat, Stop) {
    run(
        code,
        |c| {
            c.regs.r[1] = DATA;
            c.regs.r[3] = 0xabcd_1234;
        },
        count,
    )
}

#[test]
fn strex_succeeds_after_ldrex_of_the_same_address() {
    let (cpu, bus, stop) = run_exclusive(&LDREX_STREX, 2);
    assert_eq!(stop, Stop::Budget);
    assert_eq!(cpu.regs.r[2], 0, "0: the write happened");
    assert_eq!(
        &bus.0[DATA as usize..DATA as usize + 4],
        &0xabcd_1234u32.to_le_bytes()
    );
    assert_eq!(cpu.exclusive, None, "the monitor is released by strex");
}

#[test]
fn strex_fails_without_a_matching_ldrex() {
    // strex alone: the monitor is open.
    let (cpu, bus, _) = run_exclusive(&[0xe841, 0x3200], 1);
    assert_eq!(cpu.regs.r[2], 1, "1: the write is refused");
    assert_eq!(&bus.0[DATA as usize..DATA as usize + 4], &[0; 4]);
    // ldrex of one address, strex of another.
    let program = [0xe851, 0x0f00, 0xe841, 0x3201];
    let (cpu, bus, _) = run_exclusive(&program, 2);
    assert_eq!(cpu.regs.r[2], 1);
    assert_eq!(&bus.0[DATA as usize + 4..DATA as usize + 8], &[0; 4]);
    // clrex between the two.
    let program = [0xe851, 0x0f00, 0xf3bf, 0x8f2f, 0xe841, 0x3200];
    let (cpu, ..) = run_exclusive(&program, 3);
    assert_eq!(cpu.regs.r[2], 1);
}

#[test]
fn byte_and_halfword_exclusives_transfer_the_right_width() {
    // ldrexb r0, [r1] ; strexb r2, r3, [r1]
    let (cpu, bus, _) = run_exclusive(&[0xe8d1, 0x0f4f, 0xe8c1, 0x3f42], 2);
    assert_eq!(cpu.regs.r[2], 0);
    assert_eq!(&bus.0[DATA as usize..DATA as usize + 4], &[0x34, 0, 0, 0]);
    // ldrexh r0, [r1] ; strexh r2, r3, [r1]
    let (cpu, bus, _) = run_exclusive(&[0xe8d1, 0x0f5f, 0xe8c1, 0x3f52], 2);
    assert_eq!(cpu.regs.r[2], 0);
    assert_eq!(
        &bus.0[DATA as usize..DATA as usize + 4],
        &[0x34, 0x12, 0, 0]
    );
}

#[test]
fn unaligned_exclusive_accesses_fault() {
    let (_, _, stop) = run(&[0xe851, 0x0f00], |c| c.regs.r[1] = DATA + 2, 1);
    assert!(matches!(
        stop,
        Stop::UsageFault {
            kind: UsageFault::Unaligned,
            ..
        }
    ));
}

#[test]
fn a_bus_without_global_monitor_makes_exclusive_accesses_fault() {
    for program in [
        &[0xe851u16, 0x0f00][..], // ldrex
        &[0xe841, 0x3200][..],    // strex
        &[0xe8d1, 0x0f4f][..],    // ldrexb
        &[0xe8c1, 0x3f52][..],    // strexh
    ] {
        let mut bus = Refusing(Flat::with_halfwords(program));
        let mut cpu = Cpu::new();
        cpu.regs.pc = START;
        cpu.regs.r[1] = DATA;
        let stop = cpu.run(&mut bus, &mut (), 1);
        match stop {
            Stop::BusFault(fault) => {
                assert_eq!(fault.kind, FaultKind::ExclusiveUnsupported);
                assert_eq!(fault.address, DATA);
            }
            other => panic!("{program:x?} : {other:?}"),
        }
        assert_eq!(cpu.exclusive, None, "nothing was acquired");
    }
}

#[test]
fn an_exception_clears_the_exclusive_monitor() {
    let mut cpu = Cpu::new();
    cpu.exclusive = Some(DATA);
    cpu.regs.sp = 0x8000;
    let mut bus = Flat::new();
    cpu.take_exception(&mut bus, 11).unwrap();
    assert_eq!(cpu.exclusive, None);
}

#[test]
fn a_refused_memory_access_remembers_the_faulting_instruction() {
    // movs r2, #1 ; ldr r1, [r0] with r0 outside memory
    let (cpu, _, stop) = run(&[0x2201, 0x6801], |c| c.regs.r[0] = 0xffff_0000, 5);
    assert!(matches!(stop, Stop::BusFault(_)), "{stop:?}");
    assert_eq!(
        cpu.fault_pc,
        START + 2,
        "the faulting instruction is the `ldr`"
    );
    assert_eq!(
        cpu.regs.pc,
        START + 4,
        "execution would resume at the next instruction"
    );
}

// --- ARMv7E-M DSP extension and reserved hints -----------------------------------------------------

/// The text of the instruction that encodes `hw1 hw2` (disassembly).
fn text32(hw1: u16, hw2: u16) -> String {
    assert!(
        decode32(hw1, hw2).is_some(),
        "{hw1:04x} {hw2:04x} not decoded"
    );
    let lines = disassemble(
        &mut |a| {
            let words = [hw1, hw2];
            words.get(((a & !1) / 2) as usize).copied()
        },
        0,
        1,
    );
    format!("{} {}", lines[0].mnemonic, lines[0].operands)
}

#[test]
fn dsp_instructions_are_decoded() {
    for (hw1, hw2, name) in [
        (0xfa90, 0xf011, "qadd16"),
        (0xfaa0, 0xf011, "qasx"),
        (0xfae0, 0xf011, "qsax"),
        (0xfad0, 0xf011, "qsub16"),
        (0xfa80, 0xf011, "qadd8"),
        (0xfac0, 0xf011, "qsub8"),
        (0xfa90, 0xf021, "shadd16"),
        (0xfaa0, 0xf061, "uhasx"),
        (0xfae0, 0xf041, "usax"),
        (0xfa80, 0xf051, "uqadd8"),
        (0xfb20, 0x0001, "smlad"),
        (0xfb20, 0x0011, "smladx"),
        (0xfb20, 0xf001, "smuad"),
        (0xfb40, 0x0001, "smlsd"),
        (0xfb40, 0xf011, "smusdx"),
        (0xfb30, 0x0001, "smlawb"),
        (0xfb30, 0xf011, "smulwt"),
        (0xfb60, 0x0001, "smmls"),
        (0xfb60, 0x0011, "smmlsr"),
        (0xfb70, 0xf001, "usad8"),
        (0xfb70, 0x0001, "usada8"),
        (0xfbc0, 0x0081, "smlalbb"),
        (0xfbc0, 0x00b1, "smlaltt"),
        (0xfbc0, 0x00c1, "smlald"),
        (0xfbd0, 0x00d1, "smlsldx"),
        (0xf320, 0x0003, "ssat16"),
        (0xf3a0, 0x0003, "usat16"),
    ] {
        let text = text32(hw1, hw2);
        assert!(
            text.starts_with(name),
            "{hw1:04x} {hw2:04x} : {text} (attendu {name})"
        );
    }
}

#[test]
fn reserved_hints_behave_as_nop() {
    // Hints 5 to 15 of the 16-bit hints, `dbg` and `csdb` in 32 bits.
    for hw in (5..16).map(|n| 0xbf00 | (n << 4)) {
        assert_eq!(decode16(hw), Some(Instr::Nop), "{hw:04x}");
    }
    for hint in [5u16, 0x14, 0xf0, 0xff] {
        assert_eq!(
            decode32(0xf3af, 0x8000 | hint),
            Some(Instr::Nop),
            "hint {hint:#x}"
        );
    }
}

#[test]
fn udf_w_is_decoded() {
    assert_eq!(decode32(0xf7f0, 0xa123), Some(Instr::Udf { imm: 0x123 }));
    assert_eq!(decode32(0xf7ff, 0xa000), Some(Instr::Udf { imm: 0xf000 }));
}

/// `r0` and `r1` receive values, `code` is run and the processor is returned.
fn run_dsp(code: &[u16], r0: u32, r1: u32, r2: u32) -> Cpu {
    let (cpu, _, _) = run(
        code,
        |cpu| {
            cpu.regs.r[0] = r0;
            cpu.regs.r[1] = r1;
            cpu.regs.r[2] = r2;
        },
        code.len() as u64,
    );
    cpu
}

#[test]
fn saturating_arithmetic_sets_q() {
    // qadd r3, r0, r1
    let cpu = run_dsp(&[0xfa81, 0xf380], 0x7fff_ffff, 1, 0);
    assert_eq!(cpu.regs.r[3], 0x7fff_ffff);
    assert!(cpu.regs.q());
    // qdsub r3, r0, r1 : r0 - sat(2 * r1)
    let cpu = run_dsp(&[0xfa81, 0xf3b0], 100, 20, 0);
    assert_eq!(cpu.regs.r[3] as i32, 60);
    assert!(!cpu.regs.q());
}

#[test]
fn parallel_halving_and_exchange_operations() {
    // shadd16 r3, r0, r1 : (a + b) / 2 on each signed halfword.
    let cpu = run_dsp(&[0xfa90, 0xf321], 0xfffe_0004, 0x0002_fffc, 0);
    assert_eq!(cpu.regs.r[3], 0x0000_0000);
    // uasx r3, r0, r1 : the low halfword subtracts the high halfword of r1, the high one adds the low one of r1.
    let cpu = run_dsp(&[0xfaa0, 0xf341], 0x0003_0005, 0x0002_0001, 0);
    assert_eq!(cpu.regs.r[3], 0x0004_0003);
    // The GE flags: low lane 5 - 2 = 3 ≥ 0 (GE 1:0 set) ; high lane 3 + 1 without carry (GE 3:2 cleared).
    assert_eq!(cpu.regs.ge(), 0b0011);
}

#[test]
fn dual_multiplies_and_sad() {
    // smlad r3, r0, r1, r2 : r0.lo * r1.lo + r0.hi * r1.hi + r2
    let cpu = run_dsp(&[0xfb20, 0x2301], 0x0003_0002, 0x0005_0004, 10);
    assert_eq!(cpu.regs.r[3], 2 * 4 + 3 * 5 + 10);
    // smladx : the halfwords of r1 are swapped
    let cpu = run_dsp(&[0xfb20, 0x2311], 0x0003_0002, 0x0005_0004, 10);
    assert_eq!(cpu.regs.r[3], 2 * 5 + 3 * 4 + 10);
    // smlsd : difference of the products
    let cpu = run_dsp(&[0xfb40, 0x2301], 0x0003_0002, 0x0005_0004, 0);
    assert_eq!(cpu.regs.r[3] as i32, 2 * 4 - 3 * 5);
    // usad8 r3, r0, r1
    let cpu = run_dsp(&[0xfb70, 0xf301], 0x0a14_1e28, 0x0c12_2026, 0);
    assert_eq!(cpu.regs.r[3], 2 + 2 + 2 + 2);
}
