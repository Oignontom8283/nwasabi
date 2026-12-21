//! Tools shared by the integration tests.
//!
//! Each test file uses only part of them.

#![allow(dead_code)]

use std::path::PathBuf;

/// Folder of third-party `.nwa` files: `NWASABI_CORPUS`, otherwise `local/nwa` if it exists.
///
/// These applications are not distributed with the repository. Without a folder, the tests that depend on them
/// are skipped silently and do not make the suite fail.
pub fn corpus_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("NWASABI_CORPUS").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("local/nwa");
    fallback.is_dir().then_some(fallback)
}

/// `.nwa` files of the corpus, if it is present.
pub fn corpus() -> Option<Vec<(String, Vec<u8>)>> {
    let dir = corpus_dir()?;
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("corpus {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "nwa"))
        .collect();
    files.sort();
    Some(
        files
            .into_iter()
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read(&p).unwrap())
            })
            .collect(),
    )
}

/// Strict mode (`NWASABI_REQUIRE_CORPUS=1`): the corpus is required and a missing reference is an error.
pub fn corpus_required() -> bool {
    std::env::var_os("NWASABI_REQUIRE_CORPUS").is_some_and(|v| !v.is_empty() && v != "0")
}

/// Called when a test is skipped for lack of a corpus. Say so on the error output (visible with `--nocapture`); in strict mode,
/// fail: a validation that disappears without a signal must not pass for a success.
pub fn skip_without_corpus() {
    assert!(
        !corpus_required(),
        "NWASABI_REQUIRE_CORPUS is set but no corpus is available (NWASABI_CORPUS or local/nwa)"
    );
    eprintln!("test skipped: no application corpus (NWASABI_CORPUS or local/nwa)");
}

use nwasabi::elf::{
    ObjectWriter, R_ARM_ABS32, R_ARM_THM_CALL, SHF_ALLOC, SHF_EXECINSTR, SHF_WRITE, SectionId,
    SymbolBind, SymbolId, SymbolKind, SymbolSection,
};
use nwasabi::link::LayoutParams;

/// Areas reserved for applications on an N0110 under Epsilon 26.4.0 (values read from the
/// `UserlandHeader` of this firmware).
pub fn n0110_layout() -> LayoutParams {
    LayoutParams {
        flash_start: 0x9020_0000,
        flash_length: 0x1f_0000,
        ram_start: 0x2001_18a4,
        ram_length: 0x2003_7000 - 0x2001_18a4,
        trampoline_address: 0x9002_0038,
    }
}

/// CRC-32 (IEEE 802.3 polynomial, as in zlib): used to summarize an image in the reference files.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Number of references of each kind that `main` can hold.
const SLOTS: usize = 8;
/// Offset, in `main`, of the first word slot (after `bx lr` and some padding).
pub const WORD_SLOTS_AT: u32 = 4;
/// Offset, in `main`, of the first call slot (after the word slots).
pub const CALL_SLOTS_AT: u32 = WORD_SLOTS_AT + 4 * SLOTS as u32;

/// A minimal application built by hand: `main`, the API level, a name and an icon.
///
/// `main` is a `bx lr` function followed by slots that the tests fill with
/// [`SyntheticApp::word_ref`] (a word that will hold an address) and [`SyntheticApp::call`] (a
/// `bl`). Everything that `main` references stays in the image, the rest is removed.
pub struct SyntheticApp {
    pub writer: ObjectWriter,
    pub main_section: SectionId,
    pub main_symbol: SymbolId,
    words: usize,
    calls: usize,
}

/// Required sections that can be omitted to test errors.
pub const API_LEVEL: &str = ".rodata.eadk_api_level";
pub const NAME: &str = ".rodata.eadk_app_name";
pub const ICON: &str = ".rodata.eadk_app_icon";

pub fn synthetic_app() -> SyntheticApp {
    synthetic_app_with(0u32.to_le_bytes().to_vec(), &[])
}

/// Like [`synthetic_app`], with a chosen API level content and omitted sections.
pub fn synthetic_app_with(api_level: Vec<u8>, skip: &[&str]) -> SyntheticApp {
    let mut w = ObjectWriter::new();
    let mut code = vec![0x70, 0x47, 0x00, 0xbf]; // bx lr ; nop
    code.extend(std::iter::repeat_n(0, 4 * SLOTS)); // word slots
    for _ in 0..SLOTS {
        code.extend([0xff, 0xf7, 0xfe, 0xff]); // bl -4: value left by the assembler
    }
    let main_section = w.add_section(".text.main", SHF_ALLOC | SHF_EXECINSTR, 4, &code);
    let main_symbol = w.add_symbol(
        "main",
        1,
        code.len() as u32,
        SymbolBind::Global,
        SymbolKind::Func,
        SymbolSection::Section(main_section.0),
    );
    let header: [(&str, u32, u32, &[u8]); 3] = [
        (API_LEVEL, SHF_ALLOC, 4, &api_level),
        (NAME, SHF_ALLOC, 1, b"Test\0"),
        (ICON, SHF_ALLOC | SHF_WRITE, 1, &[1, 2, 3, 4, 5, 6, 7, 8]),
    ];
    for (name, flags, align, data) in header {
        if !skip.contains(&name) {
            w.add_section(name, flags, align, data);
        }
    }
    SyntheticApp {
        writer: w,
        main_section,
        main_symbol,
        words: 0,
        calls: 0,
    }
}

impl SyntheticApp {
    /// `main` now holds a word equal to the address of `target`; returns its offset in `main`.
    pub fn word_ref(&mut self, target: SymbolId) -> u32 {
        assert!(self.words < SLOTS);
        let offset = WORD_SLOTS_AT + 4 * self.words as u32;
        self.words += 1;
        self.writer
            .add_relocation(self.main_section, offset, target, R_ARM_ABS32);
        offset
    }

    /// `main` now holds a `bl target`; returns its offset in `main`.
    pub fn call(&mut self, target: SymbolId) -> u32 {
        assert!(self.calls < SLOTS);
        let offset = CALL_SLOTS_AT + 4 * self.calls as u32;
        self.calls += 1;
        self.writer
            .add_relocation(self.main_section, offset, target, R_ARM_THM_CALL);
        offset
    }

    /// Adds a `bx lr` function in its own section and returns its symbol.
    pub fn function(&mut self, name: &str) -> SymbolId {
        let section = self.writer.add_section(
            &format!(".text.{name}"),
            SHF_ALLOC | SHF_EXECINSTR,
            4,
            &[0x70, 0x47, 0, 0],
        );
        self.writer.add_symbol(
            name,
            1,
            4,
            SymbolBind::Global,
            SymbolKind::Func,
            SymbolSection::Section(section.0),
        )
    }

    pub fn finish(self) -> Vec<u8> {
        self.writer.finish()
    }
}

/// An application whose `main` is the given Thumb code (without system call or reference): used to test
/// what the processor does for a specific instruction, in a real installed application.
#[allow(dead_code)]
pub fn app_running(code: &[u8]) -> Vec<u8> {
    let mut w = ObjectWriter::new();
    let main_section = w.add_section(".text.main", SHF_ALLOC | SHF_EXECINSTR, 4, code);
    w.add_symbol(
        "main",
        1,
        code.len() as u32,
        SymbolBind::Global,
        SymbolKind::Func,
        SymbolSection::Section(main_section.0),
    );
    w.add_section(API_LEVEL, SHF_ALLOC, 4, &0u32.to_le_bytes());
    w.add_section(NAME, SHF_ALLOC, 1, b"Test\0");
    w.add_section(ICON, SHF_ALLOC | SHF_WRITE, 1, &[1, 2, 3, 4, 5, 6, 7, 8]);
    w.finish()
}

/// Undefined symbol (to be resolved by the linker).
pub fn undefined(w: &mut ObjectWriter, name: &str, bind: SymbolBind) -> SymbolId {
    w.add_symbol(
        name,
        0,
        0,
        bind,
        SymbolKind::NoType,
        SymbolSection::Undefined,
    )
}

/// Encodes an RGBA image as PNG (used to look at a screenshot).
pub fn png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(rgba).expect("PNG data");
    writer.finish().expect("end of PNG");
    out
}

/// Compares `actual` to the reference file `tests/golden/<name>.snap`. After an intended change, `INSTA_UPDATE=always cargo test`
/// rewrites the file (see the `insta` library).
pub fn snapshot(name: &str, actual: String) {
    insta::with_settings!({
        snapshot_path => "../golden",
        prepend_module_to_snapshot => false,
        omit_expression => true,
    }, {
        insta::assert_snapshot!(name, actual);
    });
}
