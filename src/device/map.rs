//! The memory map of a device: which areas exist, where, and with what permissions.

use crate::memory::{Memory, MemoryError, Perms, RegionKind, RegionSpec};
use crate::profile::{EXTERNAL_FLASH_BASE, EXTERNAL_FLASH_SIZE, FirmwareProfile, Model};

/// Start of the internal flash as seen by the AXI bus (the bootloader lives there).
const INTERNAL_FLASH_BASE: u32 = 0x0800_0000;
/// Start of the same flash as seen by the ITCM bus (N0110 and N0115).
const ITCM_BASE: u32 = 0x0020_0000;

fn region(
    name: &str,
    base: u32,
    size: u32,
    perms: Perms,
    kind: RegionKind,
    fill: u8,
) -> RegionSpec {
    RegionSpec {
        name: name.to_owned(),
        base,
        size,
        perms,
        kind,
        fill,
    }
}

/// Creates the areas of the device described by `profile`.
///
/// - the 8 MiB external flash (read and execute only: the application cannot
///   write it);
/// - the SRAM accessible to the application;
/// - the kernel SRAM, which exists but where the application has no permission;
/// - the internal flash (bootloader), empty: nwasabi ships no Epsilon code.
///
/// `ram_fill` is the initial value of RAM bytes never written.
pub fn build_memory(profile: &FirmwareProfile, ram_fill: u8) -> Result<Memory, MemoryError> {
    let mut memory = Memory::new();
    memory.add_region(region(
        "flash_ext",
        EXTERNAL_FLASH_BASE,
        EXTERNAL_FLASH_SIZE,
        Perms::READ_EXECUTE,
        RegionKind::Flash,
        0xff,
    ))?;
    let kernel_sram = profile.kernel_sram_base();
    memory.add_region(region(
        "sram",
        profile.sram_base(),
        kernel_sram - profile.sram_base(),
        Perms::READ_WRITE_EXECUTE,
        RegionKind::Ram,
        ram_fill,
    ))?;
    memory.add_region(region(
        "sram_kernel",
        kernel_sram,
        profile.kernel_sram_size,
        Perms::NONE,
        RegionKind::Reserved,
        0,
    ))?;
    // The processor's fault registers (read-only for the application: see `scb`).
    memory.add_region(region(
        "scs",
        crate::scb::SCS_BASE,
        crate::scb::SCS_SIZE,
        Perms::READ_ONLY,
        RegionKind::Reserved,
        0,
    ))?;
    crate::scb::reset(&mut memory)?;
    match profile.model {
        Model::N0110 | Model::N0115 => {
            memory.add_region(region(
                "internal_flash",
                INTERNAL_FLASH_BASE,
                0x1_0000,
                Perms::READ_EXECUTE,
                RegionKind::Flash,
                0xff,
            ))?;
            memory.add_region(region(
                "bootloader_itcm",
                ITCM_BASE,
                0x1_0000,
                Perms::READ_EXECUTE,
                RegionKind::Flash,
                0xff,
            ))?;
        }
        Model::N0120 => {
            memory.add_region(region(
                "internal_flash",
                INTERNAL_FLASH_BASE,
                0x8_0000,
                Perms::READ_EXECUTE,
                RegionKind::Flash,
                0xff,
            ))?;
        }
    }
    Ok(memory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_gets_the_expected_regions() {
        for model in Model::ALL {
            let profile = FirmwareProfile::default_for(model);
            let memory = build_memory(&profile, 0).unwrap();
            let names: Vec<String> = memory.regions().into_iter().map(|r| r.name).collect();
            assert!(names.contains(&"flash_ext".to_owned()), "{}", model.name());
            assert!(names.contains(&"sram".to_owned()));
            assert!(names.contains(&"sram_kernel".to_owned()));
        }
    }

    #[test]
    fn sram_is_split_between_the_application_and_the_kernel() {
        let profile = FirmwareProfile::default_for(Model::N0110);
        let memory = build_memory(&profile, 0).unwrap();
        let find = |name: &str| {
            memory
                .regions()
                .into_iter()
                .find(|r| r.name == name)
                .unwrap()
        };
        let (app, kernel) = (find("sram"), find("sram_kernel"));
        assert_eq!((app.base, app.size), (0x2000_0000, 0x3_f000));
        assert_eq!((kernel.base, kernel.size), (0x2003_f000, 0x1000));
        assert_eq!(kernel.perms, Perms::NONE);
        assert_eq!(app.base + app.size, kernel.base);
    }
}
