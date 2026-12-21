//! The "EADK runtime": the small object that NumWorks' flashing tool links with each
//! application, and that gives it its system calls.
//!
//! On the calculator, an application calls for example `eadk_display_push_rect`; this
//! function does not exist in the `.nwa`: it comes from an object supplied at link time,
//! made of a few instructions (`svc #N` then return). nwasabi builds an equivalent object
//! so that the application's calls reach, as on the real machine, an
//! `svc` instruction that the simulated kernel handles.
//!
//! The object also provides `_start` (initialization of `.data` and `.bss`, then call to `main`) and
//! the few support functions of the C library (`_sbrk`, `_write`...).
//!
//! The instructions are written here as bytes, with their disassembly in a comment; they
//! were checked with the GNU assembler for ARM.

use crate::elf::{
    ObjectWriter, R_ARM_ABS32, R_ARM_THM_CALL, SHF_ALLOC, SHF_EXECINSTR, SHF_WRITE, SymbolBind,
    SymbolKind, SymbolSection,
};

/// System call numbers (`svc #N`) of the official firmware's EADK functions, with the name of the
/// matching C function. These numbers are those of the Epsilon kernel.
pub const EADK_SVC: &[(&str, u8)] = &[
    ("eadk_backlight_brightness", 1),
    ("eadk_backlight_set_brightness", 2),
    ("eadk_display_pull_rect", 18),
    ("eadk_display_push_rect", 19),
    ("eadk_display_push_rect_uniform", 20),
    ("eadk_display_wait_for_vblank", 21),
    ("eadk_event_get", 23),
    ("eadk_keyboard_pop_state", 33),
    ("eadk_keyboard_scan", 34),
    ("eadk_random", 45),
    ("eadk_timing_millis", 48),
    ("eadk_timing_msleep", 49),
    ("eadk_timing_usleep", 50),
];

/// Functions declared in `eadk.h` but that the official firmware does not provide to
/// applications (a real device refuses to link them). nwasabi can offer them as an option.
pub const EADK_EXTENDED_SVC: &[(&str, u8)] = &[
    ("eadk_battery_is_charging", 3),
    ("eadk_battery_level", 4),
    ("eadk_battery_voltage", 5),
    ("eadk_usb_is_plugged", 52),
];

/// Private nwasabi system call: the userland `drawString` function (text on screen), reachable
/// through the vector table that the `UserlandHeader` publishes. It is not linked to the application.
pub const SVC_DRAW_STRING: u8 = 0x80;
/// Private nwasabi system call: `_sbrk` (heap growth).
pub const SVC_SBRK: u8 = 0x81;
/// Private nwasabi system call: `_write` (text output).
pub const SVC_WRITE: u8 = 0x82;
/// Private nwasabi system call: end of the application (return from `main`). The simulated kernel puts
/// the address of a stub that runs it in `lr` at launch.
pub const SVC_EXIT: u8 = 0x89;

/// Names of the symbols that the linker itself defines (as a linker script would).
pub mod linker_symbols {
    pub const TRAMPOLINE: &str = "_userland_trampoline_address";
    pub const HEAP_START: &str = "_heap_start";
    pub const HEAP_END: &str = "_heap_end";
    pub const DATA_START_FLASH: &str = "_data_section_start_flash";
    pub const DATA_START_RAM: &str = "_data_section_start_ram";
    pub const DATA_END_RAM: &str = "_data_section_end_ram";
    pub const BSS_START_RAM: &str = "_bss_section_start_ram";
    pub const BSS_END_RAM: &str = "_bss_section_end_ram";
    pub const APP_END: &str = "_eadk_app_end";
    pub const EXTERNAL_DATA_START: &str = "_eadk_external_data_start";
    pub const EXTERNAL_DATA_SIZE: &str = "_eadk_external_data_size";
}

/// `_start`: copies `.data` from flash to RAM, zeroes `.bss`, calls `main(0, NULL)`.
///
/// ```text
///  0: push {r4, lr}
///  2: ldr r0, =_data_section_start_ram      ; pool word at 0x30
///  4: ldr r1, =_data_section_start_flash    ; 0x34
///  6: ldr r2, =_data_section_end_ram        ; 0x38
///  8: cmp r0, r2 ; bcs 0x16                 ; copy loop
///  c: ldrb r3, [r1], #1 ; strb r3, [r0], #1 ; b 0x8
/// 16: ldr r0, =_bss_section_start_ram       ; 0x3c
/// 18: ldr r2, =_bss_section_end_ram         ; 0x40
/// 1a: movs r3, #0
/// 1c: cmp r0, r2 ; bcs 0x26                 ; zeroing loop
/// 20: strb r3, [r0], #1 ; b 0x1c
/// 26: movs r0, #0 ; movs r1, #0
/// 2a: bl main                               ; relocation R_ARM_THM_CALL
/// 2e: pop {r4, pc}
/// ```
const START_CODE: [u16; 24] = [
    0xb510, 0x480b, 0x490b, 0x4a0c, 0x4290, 0xd204, 0xf811, 0x3b01, 0xf800, 0x3b01, 0xe7f8, 0x4809,
    0x4a09, 0x2300, 0x4290, 0xd202, 0xf800, 0x3b01, 0xe7fa, 0x2000, 0x2100, 0xf7ff, 0xfffe, 0xbd10,
];
/// Offset of the `bl main` instruction in `_start`.
const START_BL_OFFSET: u32 = 0x2a;
/// Symbols of the five words of `_start`'s constant pool (from offset 0x30).
const START_POOL: [&str; 5] = [
    linker_symbols::DATA_START_RAM,
    linker_symbols::DATA_START_FLASH,
    linker_symbols::DATA_END_RAM,
    linker_symbols::BSS_START_RAM,
    linker_symbols::BSS_END_RAM,
];

/// `eadk_display_draw_string`: jumps to the function whose address is stored in the userland
/// table (the "trampoline"), exactly like the official runtime.
///
/// ```text
/// 0: ldr.w ip, [pc, #8]    ; ip = _userland_trampoline_address (word at 0xc)
/// 4: ldr.w ip, [ip]        ; ip = userland function
/// 8: bx ip
/// a: nop
/// ```
const DRAW_STRING_CODE: [u16; 6] = [0xf8df, 0xc008, 0xf8dc, 0xc000, 0x4760, 0xbf00];

fn halfwords(code: &[u16]) -> Vec<u8> {
    code.iter().flat_map(|h| h.to_le_bytes()).collect()
}

fn add_function(w: &mut ObjectWriter, name: &str, code: &[u8]) -> crate::elf::SectionId {
    let section = w.add_section(&format!(".text.{name}"), SHF_ALLOC | SHF_EXECINSTR, 4, code);
    // Bit 0 set: ARM convention for a Thumb function.
    w.add_symbol(
        name,
        1,
        code.len() as u32,
        SymbolBind::Global,
        SymbolKind::Func,
        SymbolSection::Section(section.0),
    );
    section
}

/// Function that only returns `value`: `movs r0, #value` or `mov.w r0, #-1`, then `bx lr`.
fn constant_function(w: &mut ObjectWriter, name: &str, value: i32) {
    let mut code = match value {
        -1 => halfwords(&[0xf04f, 0x30ff]),
        0..=255 => halfwords(&[0x2000 | value as u16]),
        _ => unreachable!("unexpected constant"),
    };
    code.extend_from_slice(&0x4770u16.to_le_bytes()); // bx lr
    add_function(w, name, &code);
}

/// Builds the runtime's ELF object. `extended` adds the functions of [`EADK_EXTENDED_SVC`].
pub fn build_runtime(extended: bool) -> Vec<u8> {
    let mut w = ObjectWriter::new();
    let undefined = |w: &mut ObjectWriter, name: &str| {
        w.add_symbol(
            name,
            0,
            0,
            SymbolBind::Global,
            SymbolKind::NoType,
            SymbolSection::Undefined,
        )
    };

    // The EADK functions: `svc #N` then `bx lr` (results are already in r0/r1/s0).
    let extra: &[(&str, u8)] = if extended { EADK_EXTENDED_SVC } else { &[] };
    for &(name, number) in EADK_SVC.iter().chain(extra) {
        add_function(
            &mut w,
            name,
            &halfwords(&[0xdf00 | u16::from(number), 0x4770]),
        );
    }

    // C library support functions.
    add_function(
        &mut w,
        "_sbrk",
        &halfwords(&[0xdf00 | u16::from(SVC_SBRK), 0x4770]),
    );
    add_function(
        &mut w,
        "_write",
        &halfwords(&[0xdf00 | u16::from(SVC_WRITE), 0x4770]),
    );
    constant_function(&mut w, "_read", 0);
    constant_function(&mut w, "_lseek", 0);
    constant_function(&mut w, "_fstat", 0);
    constant_function(&mut w, "_isatty", 1);
    constant_function(&mut w, "_open", -1);
    constant_function(&mut w, "_close", -1);

    // eadk_display_draw_string goes through the userland trampoline.
    let mut code = halfwords(&DRAW_STRING_CODE);
    code.extend_from_slice(&[0; 4]);
    let draw = add_function(&mut w, "eadk_display_draw_string", &code);
    let trampoline = undefined(&mut w, linker_symbols::TRAMPOLINE);
    w.add_relocation(draw, 0xc, trampoline, R_ARM_ABS32);

    // _start.
    let mut code = halfwords(&START_CODE);
    code.extend_from_slice(&[0; 4 * START_POOL.len()]);
    let start = add_function(&mut w, "_start", &code);
    let main = undefined(&mut w, "main");
    w.add_relocation(start, START_BL_OFFSET, main, R_ARM_THM_CALL);
    for (i, name) in START_POOL.iter().enumerate() {
        let symbol = undefined(&mut w, name);
        w.add_relocation(start, 0x30 + 4 * i as u32, symbol, R_ARM_ABS32);
    }

    // eadk_external_data and eadk_external_data_size: two variables initialized with
    // the address and size of the external data (so in .data, copied to RAM by _start).
    let ext_start = undefined(&mut w, linker_symbols::EXTERNAL_DATA_START);
    let ext_size = undefined(&mut w, linker_symbols::EXTERNAL_DATA_SIZE);
    for (name, target) in [
        ("eadk_external_data", ext_start),
        ("eadk_external_data_size", ext_size),
    ] {
        let section = w.add_section(&format!(".data.{name}"), SHF_ALLOC | SHF_WRITE, 4, &[0; 4]);
        w.add_symbol(
            name,
            0,
            4,
            SymbolBind::Global,
            SymbolKind::Object,
            SymbolSection::Section(section.0),
        );
        w.add_relocation(section, 0, target, R_ARM_ABS32);
    }
    w.finish()
}

/// ELF object that carries an application's external data (`eadk_external_data`), like the one
/// the flashing tool builds: a read-only section `.rodata.eadk_external_data`
/// and two symbols, `_eadk_external_data_start` (address) and `_eadk_external_data_size` (size,
/// absolute symbol).
pub fn build_external_data(data: &[u8]) -> Vec<u8> {
    let mut w = ObjectWriter::new();
    let section = w.add_section(".rodata.eadk_external_data", SHF_ALLOC, 1, data);
    w.add_symbol(
        linker_symbols::EXTERNAL_DATA_START,
        0,
        data.len() as u32,
        SymbolBind::Global,
        SymbolKind::NoType,
        SymbolSection::Section(section.0),
    );
    w.add_symbol(
        linker_symbols::EXTERNAL_DATA_SIZE,
        data.len() as u32,
        0,
        SymbolBind::Global,
        SymbolKind::NoType,
        SymbolSection::Absolute,
    );
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elf::{ElfObject, Limits};

    fn find<'a>(elf: &'a ElfObject<'_>, name: &str) -> &'a crate::elf::Symbol {
        elf.symbols
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("symbol {name} missing"))
    }

    #[test]
    fn svc_numbers_are_unique_and_fit_in_svc_immediate() {
        let mut numbers: Vec<u8> = EADK_SVC
            .iter()
            .chain(EADK_EXTENDED_SVC)
            .map(|&(_, n)| n)
            .collect();
        numbers.extend([SVC_DRAW_STRING, SVC_SBRK, SVC_WRITE, SVC_EXIT]);
        let count = numbers.len();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), count, "two functions share an svc number");
    }

    #[test]
    fn runtime_defines_every_eadk_function_as_a_thumb_function() {
        let bytes = build_runtime(true);
        let elf = ElfObject::parse(&bytes, &Limits::default()).unwrap();
        for &(name, number) in EADK_SVC.iter().chain(EADK_EXTENDED_SVC) {
            let symbol = find(&elf, name);
            assert!(
                symbol.is_thumb_function(),
                "{name} must be a Thumb function"
            );
            let section = match symbol.section {
                SymbolSection::Section(s) => s,
                other => panic!("{name}: unexpected section {other:?}"),
            };
            // svc #N (0xdfNN) then bx lr (0x4770), little-endian.
            assert_eq!(
                elf.section_data(section),
                [number, 0xdf, 0x70, 0x47],
                "{name}"
            );
        }
    }

    #[test]
    fn extended_functions_exist_only_when_requested() {
        let plain = build_runtime(false);
        let elf = ElfObject::parse(&plain, &Limits::default()).unwrap();
        assert!(!elf.symbols.iter().any(|s| s.name == "eadk_battery_level"));
        let extended = build_runtime(true);
        let elf = ElfObject::parse(&extended, &Limits::default()).unwrap();
        assert!(elf.symbols.iter().any(|s| s.name == "eadk_battery_level"));
    }

    #[test]
    fn start_calls_main_and_loads_the_five_linker_symbols() {
        let bytes = build_runtime(false);
        let elf = ElfObject::parse(&bytes, &Limits::default()).unwrap();
        let start = match find(&elf, "_start").section {
            SymbolSection::Section(s) => s,
            _ => panic!("_start not defined"),
        };
        let relocations = elf.relocations(start);
        let targets: Vec<(u32, u8, &str)> = relocations
            .iter()
            .map(|r| {
                (
                    r.offset,
                    r.kind,
                    elf.symbols[r.symbol as usize].name.as_str(),
                )
            })
            .collect();
        assert_eq!(targets[0], (0x2a, R_ARM_THM_CALL, "main"));
        let pool: Vec<&str> = targets[1..].iter().map(|t| t.2).collect();
        assert_eq!(pool, START_POOL);
        assert!(targets[1..].iter().all(|t| t.1 == R_ARM_ABS32));
        // The code takes 0x30 bytes, followed by the five pool words.
        assert_eq!(elf.section_data(start).len(), 0x30 + 20);
    }

    #[test]
    fn external_data_object_exposes_start_and_size() {
        let bytes = build_external_data(&[1, 2, 3, 4, 5]);
        let elf = ElfObject::parse(&bytes, &Limits::default()).unwrap();
        let start = find(&elf, linker_symbols::EXTERNAL_DATA_START);
        assert_eq!((start.value, start.size), (0, 5));
        let size = find(&elf, linker_symbols::EXTERNAL_DATA_SIZE);
        assert_eq!((size.section, size.value), (SymbolSection::Absolute, 5));
        let section = elf.section_by_name(".rodata.eadk_external_data").unwrap();
        assert_eq!(elf.section_data(section), [1, 2, 3, 4, 5]);
    }
}
