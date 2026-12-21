//! ELF reading of all the corpus `.nwa` files (if the corpus is present: `NWASABI_CORPUS` or `local/nwa`).

mod support;

use nwasabi::elf::{ElfObject, Limits};

#[test]
fn every_nwa_of_the_corpus_is_a_valid_arm_relocatable() {
    let Some(files) = support::corpus() else {
        return support::skip_without_corpus();
    };
    assert!(!files.is_empty(), "the corpus folder contains no .nwa");
    for (name, bytes) in &files {
        let elf =
            ElfObject::parse(bytes, &Limits::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
        // The three sections required by the external application format.
        for required in [
            ".rodata.eadk_app_name",
            ".rodata.eadk_api_level",
            ".rodata.eadk_app_icon",
        ] {
            assert!(
                elf.section_by_name(required).is_some(),
                "{name}: section {required} absente"
            );
        }
        // The C entry point.
        assert!(
            elf.symbols
                .iter()
                .any(|s| s.name == "main" && s.is_defined()),
            "{name}: main symbol missing"
        );
        assert_eq!(
            elf.header.abi_version(),
            5,
            "{name}: ABI ARM EABI v5 attendue"
        );
    }
}
