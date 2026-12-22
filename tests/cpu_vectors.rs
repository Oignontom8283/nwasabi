//! Replays on the nwasabi processor the test programs produced by
//! `tests/cpu/generate_vectors.py` (run by QEMU) and compares the results byte for byte.

use std::fs;
use std::path::PathBuf;

use nwasabi::cpu::{Cpu, Hooks, Stop};
use nwasabi::memory::{Memory, Perms, RegionKind, RegionSpec};

/// Address of the results area and size of each case (see the generator).
const OUT: u32 = 0x2001_0000;
const CASE_WORDS: usize = 29;
/// Cases of the floating-point batches: 12 registers, APSR, FPSCR, s0-s31, 16 buffer words.
const FP_CASE_WORDS: usize = 62;
const MARKER: u32 = 0x00c0_ffee;

struct NoHooks;
impl Hooks for NoHooks {}

fn region(name: &str, base: u32, size: u32) -> RegionSpec {
    RegionSpec {
        name: name.into(),
        base,
        size,
        perms: Perms::READ_WRITE_EXECUTE,
        kind: RegionKind::Ram,
        fill: 0,
    }
}

/// Folder of the vectors: `tests/golden/cpu`, or the one named by `NWASABI_CPU_VECTORS` (to try
/// other vectors produced with another generator seed).
fn vectors_dir() -> PathBuf {
    match std::env::var_os("NWASABI_CPU_VECTORS") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/cpu"),
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap())
}

/// Name of the i-th value recorded in a case.
fn slot_name(i: usize, fp: bool) -> String {
    match (i, fp) {
        (0..=11, _) => format!("r{i}"),
        (12, _) => "apsr".to_owned(),
        (13, true) => "fpscr".to_owned(),
        (14..=45, true) => format!("s{}", i - 14),
        (n, true) => format!("tampon[{}]", n - 46),
        (n, false) => format!("tampon[{}]", n - 13),
    }
}

/// Text of each case, from the `.cases` file.
fn case_texts(path: &std::path::Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut cases: Vec<String> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') && line[1..].chars().all(|c| c.is_ascii_digit()) {
            cases.push(String::new());
        } else if let Some(last) = cases.last_mut() {
            last.push_str(line);
            last.push('\n');
        }
    }
    cases
}

/// Runs a batch and returns the differences (readable text), empty if everything matches.
fn run_batch(name: &str) -> Vec<String> {
    let dir = vectors_dir();
    let program = fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let expected = fs::read(dir.join(format!("{name}.expected"))).unwrap();
    let cases = case_texts(&dir.join(format!("{name}.cases")));
    let fp = name
        .split_once('_')
        .is_some_and(|(_, rest)| rest.starts_with("fp_"));
    let words = if fp { FP_CASE_WORDS } else { CASE_WORDS };
    let count = (expected.len() - 4) / (4 * words);

    let mut memory = Memory::new();
    // QEMU does not have the calculator's limit: exclusive accesses are allowed in RAM there.
    memory.allow_exclusive_accesses(true);
    memory.add_region(region("code", 0, 0x4_0000)).unwrap();
    memory
        .add_region(region("ram", 0x2000_0000, 0x4_0000))
        .unwrap();
    // The programs write CPACR to enable the FPU: these writes are accepted.
    memory
        .add_region(region("scs", 0xe000_e000, 0x1000))
        .unwrap();
    memory.write_bytes(0, &program).unwrap();

    let mut cpu = Cpu::new();
    cpu.regs.sp = memory.read_u32(0).unwrap();
    cpu.regs.pc = memory.read_u32(4).unwrap() & !1;
    let stop = cpu.run(&mut memory, &mut NoHooks, 20_000_000);
    let mut problems = Vec::new();
    if !matches!(stop, Stop::Breakpoint { .. }) {
        problems.push(format!(
            "{name}: unexpected stop {stop:?} at pc={:#x}",
            cpu.regs.pc
        ));
    }

    let actual = memory.read_bytes(OUT, expected.len() as u32).unwrap();
    for i in 0..count {
        let a = &actual[4 * words * i..4 * words * (i + 1)];
        let e = &expected[4 * words * i..4 * words * (i + 1)];
        if a != e {
            let mut text = format!(
                "{name} case #{i} :\n{}",
                cases.get(i).map_or("", String::as_str)
            );
            for slot in 0..words {
                let (got, want) = (word(a, slot), word(e, slot));
                if got != want {
                    text += &format!(
                        "  {} : nwasabi {got:#010x}, QEMU {want:#010x}\n",
                        slot_name(slot, fp)
                    );
                }
            }
            problems.push(text);
        }
    }
    if word(&actual, count * words) != MARKER && problems.is_empty() {
        problems.push(format!("{name}: end marker missing"));
    }
    problems
}

fn check(name: &str) {
    let problems = run_batch(name);
    assert!(
        problems.is_empty(),
        "{} difference(s) with QEMU (first ones):\n{}",
        problems.len(),
        problems
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// One test per batch of vectors.
macro_rules! batches {
    ($($test:ident => $file:literal,)*) => {
        $(#[test] fn $test() { check($file); })*
    };
}

batches! {
    thumb16_instructions_match_qemu => "00_thumb16",
    it_blocks_match_qemu => "01_it_blocks",
    thumb32_data_processing_matches_qemu => "02_thumb32_dp",
    bitfield_and_saturation_match_qemu => "03_bitfield",
    extend_and_parallel_match_qemu => "04_extend_parallel",
    multiply_and_divide_match_qemu => "05_multiply",
    memory_accesses_match_qemu => "06_memory",
    branches_match_qemu => "07_branches",
    system_instructions_match_qemu => "08_system",
    fp_arithmetic_matches_qemu => "09_fp_arith",
    fp_transfers_and_status_match_qemu => "10_fp_core_and_status",
    fp_memory_accesses_match_qemu => "11_fp_memory",
    fp_v8_extensions_match_qemu => "12_fp_v8",
    fp_double_precision_matches_qemu => "13_fp_double",
    fp_half_precision_and_fixed_point_match_qemu => "14_fp_half_and_fixed",
    exclusive_accesses_match_qemu => "15_exclusive",
    dsp_extension_matches_qemu => "16_dsp",
}
