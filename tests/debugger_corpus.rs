//! The debug information of real applications (the `local/nwa` corpus, skipped if absent) reads without
//! error, and their addresses are found again in the line table.

mod support;

use nwasabi::emulator::Emulator;
use nwasabi::profile::Model;

#[test]
fn real_applications_debug_info_is_readable() {
    let Some(apps) = support::corpus() else {
        return support::skip_without_corpus();
    };
    let (mut with, mut total) = (0, 0);
    for (name, nwa) in apps {
        let mut emu = Emulator::new(Model::N0110).unwrap();
        if emu.install_nwa(&nwa, None).is_err() {
            continue;
        }
        total += 1;
        let started = std::time::Instant::now();
        let Some(info) = emu.debug_info() else {
            continue;
        };
        with += 1;
        let ms = started.elapsed().as_millis();
        eprintln!(
            "{name}: {} fonctions, {} lignes, {} types, {} globales, {ms} ms",
            info.functions.len(),
            info.rows().len(),
            info.type_count(),
            info.globals.len()
        );
        // Each function has a line at its start address (except functions written in assembly).
        let mapped = info
            .functions
            .iter()
            .filter(|f| info.line_at(f.low).is_some())
            .count();
        assert!(
            mapped * 2 >= info.functions.len(),
            "{name}: {mapped}/{} functions have a line",
            info.functions.len()
        );
        assert!(ms < 5_000, "{name} : lecture trop longue ({ms} ms)");
    }
    eprintln!("{with} applications out of {total} have debug information");
}
