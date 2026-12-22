//! Emulators inside the emulator: nofrendo (NES) and Peanut-GB (Game Boy) are corpus applications
//! that run a given ROM as "external data". Here we build for them two tiny
//! hand-written ROMs that paint the whole screen one colour: if the calculator
//! screen changes the right way, hundreds of thousands of instructions
//! (emulated 6502 or Sharp LR35902 processor, PPU, display) ran correctly.

mod support;

use nwasabi::emulator::{Emulator, RunStop};
use nwasabi::profile::Model;

/// NES ROM (mapper 0, 16 KiB of program) that sets the PPU background colour then loops.
fn nes_rom() -> Vec<u8> {
    #[rustfmt::skip]
    let code = [
        0x78, 0xd8, 0xa2, 0xff, 0x9a,             // sei ; cld ; ldx #$ff ; txs
        0xa9, 0x3f, 0x8d, 0x06, 0x20,             // lda #$3f ; sta $2006
        0xa9, 0x00, 0x8d, 0x06, 0x20,             // lda #$00 ; sta $2006   (adresse $3f00 : palette)
        0xa9, 0x21, 0x8d, 0x07, 0x20,             // lda #$21 ; sta $2007   (couleur de fond : bleu clair)
        0xa9, 0x00, 0x8d, 0x05, 0x20, 0x8d, 0x05, 0x20, // scroll to zero
        0xa9, 0x0a, 0x8d, 0x01, 0x20,             // lda #$0a ; sta $2001   (show the background)
        0x4c, 0x21, 0xc0,                         // loop: jmp loop
    ];
    let mut prg = code.to_vec();
    prg.resize(0x4000 - 6, 0);
    prg.extend_from_slice(&[0x00, 0xc0, 0x00, 0xc0, 0x00, 0xc0]); // vecteurs NMI, reset, IRQ
    let mut rom = b"NES\x1a".to_vec();
    rom.extend_from_slice(&[1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // 1 × 16 Kio de PRG, 1 × 8 Kio de CHR
    rom.extend(prg);
    rom.extend(vec![0; 0x2000]);
    rom
}

/// 32 KiB Game Boy ROM that fills tile 0 (colour 1) then loops.
fn game_boy_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xc3, 0x50, 0x01]); // nop ; jp $0150
    #[rustfmt::skip]
    let code = [
        0x21, 0x00, 0x80,                         // ld hl,$8000
        0x06, 0x08,                               // ld b,8
        0x3e, 0xff, 0x22, 0xaf, 0x22, 0x05, 0x20, 0xf8, // loop: one line of the tile, 8 times
        0x18, 0xfe,                               // jr $
    ];
    rom[0x150..0x150 + code.len()].copy_from_slice(&code);
    rom[0x134..0x13c].copy_from_slice(b"NWASABI\0");
    let checksum = rom[0x134..0x14d]
        .iter()
        .fold(0u8, |x, &b| x.wrapping_sub(b).wrapping_sub(1));
    rom[0x14d] = checksum;
    rom
}

/// Runs the application with the ROM and returns the screen after `instructions` instructions.
fn run(app_prefix: &str, rom: &[u8], instructions: u64) -> Option<Vec<u16>> {
    let apps = support::corpus().or_else(|| {
        support::skip_without_corpus();
        None
    })?;
    let (_, nwa) = apps.iter().find(|(n, _)| n.starts_with(app_prefix))?;
    let mut emu = Emulator::new(Model::N0110).unwrap();
    emu.install_nwa(nwa, Some(rom)).unwrap();
    while emu.cpu.cycles < instructions {
        match emu.run(1_000_000) {
            RunStop::Fault(f) => panic!("{app_prefix} : {f:?}"),
            RunStop::Exited(code) => panic!("{app_prefix} exited (code {code})"),
            _ => {}
        }
    }
    Some(emu.kernel.display.pixels().to_vec())
}

fn pixel(screen: &[u16], x: usize, y: usize) -> u16 {
    screen[y * 320 + x]
}

#[test]
fn nofrendo_paints_the_background_color_of_a_nes_rom() {
    let Some(screen) = run("nofrendo-1.2.4", &nes_rom(), 60_000_000) else {
        return;
    };
    // 256 × 240 image centred on the 320 screen pixels: black bands of 32 pixels.
    let color = pixel(&screen, 160, 120);
    assert_ne!(color, 0, "the background is painted");
    assert_eq!(pixel(&screen, 32, 0), color);
    assert_eq!(pixel(&screen, 287, 239), color);
    assert_eq!(pixel(&screen, 5, 120), 0, "black band on the left");
    assert_eq!(pixel(&screen, 310, 120), 0, "black band on the right");
    // Light blue of the NES palette ($21): more blue than red.
    assert!(color & 0x1f > (color >> 11) & 0x1f);
}

#[test]
fn peanut_gb_draws_the_tile_of_a_game_boy_rom() {
    for app in ["peanutgb-1.2.3", "peanutgbc-1.1.2"] {
        let Some(screen) = run(app, &game_boy_rom(), 100_000_000) else {
            return;
        };
        let color = pixel(&screen, 160, 120);
        assert_ne!(color, 0, "{app}: the tile is drawn");
        assert_eq!(pixel(&screen, 40, 5), color, "{app}");
        assert_eq!(pixel(&screen, 2, 120), 0, "{app}: black band on the left");
    }
}

#[test]
fn nofrendo_refuses_an_invalid_rom_and_exits_cleanly() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (_, nwa) = apps
        .iter()
        .find(|(n, _)| n.starts_with("nofrendo-1.2.4"))
        .unwrap();
    let mut emu = Emulator::new(Model::N0110).unwrap();
    emu.install_nwa(nwa, Some(&[1, 2, 3])).unwrap();
    let stop = loop {
        match emu.run(1_000_000) {
            RunStop::Frame | RunStop::Sleep { .. } | RunStop::Budget => {}
            other => break other,
        }
        assert!(emu.cpu.cycles < 50_000_000, "does not terminate");
    };
    assert!(matches!(stop, RunStop::Exited(_)), "{stop:?}");
}
