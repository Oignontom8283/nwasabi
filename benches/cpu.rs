//! The real speed of the emulated processor, in millions of instructions per second (MIPS): `cargo bench --bench cpu`.
//!
//! This is not a test: `cargo test` never runs it. It is used to compare before and after a change to the code of the
//! processor, the bus or the simulated kernel. Each measurement runs a loop of an app installed in a real
//! device; the time per instruction is the duration divided by `INSTRUCTIONS`.

use divan::counter::ItemsCount;
use divan::{Bencher, black_box};
use nwasabi::elf::{
    ObjectWriter, SHF_ALLOC, SHF_EXECINSTR, SHF_WRITE, SectionId, SymbolBind, SymbolKind,
    SymbolSection,
};
use nwasabi::emulator::{Emulator, RunStop};
use nwasabi::profile::Model;

fn main() {
    divan::main();
}

/// Instructions run per measurement.
const INSTRUCTIONS: u64 = 2_000_000;

/// An app whose `main` is the given Thumb code (like the tests, without system calls).
fn app(code: &[u16]) -> Vec<u8> {
    let bytes: Vec<u8> = code.iter().flat_map(|hw| hw.to_le_bytes()).collect();
    let mut w = ObjectWriter::new();
    let main_section: SectionId = w.add_section(".text.main", SHF_ALLOC | SHF_EXECINSTR, 4, &bytes);
    w.add_symbol(
        "main",
        1,
        bytes.len() as u32,
        SymbolBind::Global,
        SymbolKind::Func,
        SymbolSection::Section(main_section.0),
    );
    w.add_section(".rodata.eadk_api_level", SHF_ALLOC, 4, &0u32.to_le_bytes());
    w.add_section(".rodata.eadk_app_name", SHF_ALLOC, 1, b"Bench\0");
    w.add_section(
        ".rodata.eadk_app_icon",
        SHF_ALLOC | SHF_WRITE,
        1,
        &[1, 2, 3, 4, 5, 6, 7, 8],
    );
    w.finish()
}

fn measure(bencher: Bencher, code: &[u16]) {
    let nwa = app(code);
    // The loop must run to the end of the budget: otherwise we would measure an app that stops or crashes.
    let mut check = Emulator::new(Model::N0110).unwrap();
    check.install_nwa(&nwa, None).unwrap();
    assert!(
        matches!(check.run(INSTRUCTIONS), RunStop::Budget),
        "the loop stops before the end of the budget"
    );
    bencher
        .counter(ItemsCount::new(INSTRUCTIONS as usize))
        .with_inputs(|| {
            let mut emu = Emulator::new(Model::N0110).unwrap();
            emu.install_nwa(&nwa, None).unwrap();
            emu
        })
        .bench_local_values(|mut emu| black_box(emu.run(INSTRUCTIONS)));
}

/// Arithmetic and branching: `adds`, `eors`, `lsls`, `subs`, `bne` (16-bit instructions).
#[divan::bench]
fn integer_loop(bencher: Bencher) {
    // movs r1, #0 ; loop: adds r0, #1 ; eors r1, r0 ; lsls r3, r1, #3 ; subs r2, r0, r1 ; b loop
    measure(bencher, &[0x2100, 0x3001, 0x4041, 0x00cb, 0x1a42, 0xe7fa]);
}

/// Stack reads and writes: `ldr`, `str`, `ldrb`, `strb`.
#[divan::bench]
fn memory_loop(bencher: Bencher) {
    // mov r4, sp ; loop: ldr r2, [sp, #0] ; adds r2, #1 ; str r2, [sp, #0] ; ldrb r3, [r4, #4] ; strb r2, [r4, #5] ; b loop
    measure(
        bencher,
        &[0x466c, 0x9a00, 0x3201, 0x9200, 0x7923, 0x7162, 0xe7f9],
    );
}

/// 32-bit instructions: `mul`, `add.w`, `ldr.w`.
#[divan::bench]
fn thumb2_loop(bencher: Bencher) {
    // loop: mul r1, r0, r0 ; add.w r0, r1, r0 ; ldr.w r2, [sp, #8] ; b loop
    measure(
        bencher,
        &[0xfb00, 0xf100, 0xeb01, 0x0000, 0xf8dd, 0x2008, 0xe7f8],
    );
}

/// Single-precision floating point: `vadd.f32`, `vmul.f32`.
#[divan::bench]
fn float_loop(bencher: Bencher) {
    // loop: vadd.f32 s0, s0, s1 ; vmul.f32 s1, s1, s0 ; b loop
    measure(bencher, &[0xee30, 0x0a20, 0xee60, 0x0a80, 0xe7fa]);
}
