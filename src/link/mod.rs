//! Linker: turns a `.nwa` (relocatable ELF object) into an image ready to be placed in memory,
//! as the official flashing tool does before writing the application to the calculator's flash.
//!
//! The work is done in five steps, one file each:
//! 1. resolve the symbols between the `.nwa`, the EADK runtime and the external data;
//! 2. discard the sections that nothing uses (like `--gc-sections`);
//! 3. place the sections in flash and in RAM following the layout of an external application;
//! 4. apply the relocations;
//! 5. write the application header and assemble the image.

mod error;
mod export;
mod linker;
pub mod relocate;
pub mod runtime;
pub mod thumb;

pub use error::LinkError;

use crate::elf::{ElfObject, Limits, SymbolKind};

/// Size of an external flash sector: applications are aligned to it.
pub const APP_SECTOR_SIZE: u32 = 0x1_0000;

/// Where to place the application: flash and RAM areas reserved for external applications.
///
/// These values come from the target firmware's `UserlandHeader`; they change with the model and
/// the Epsilon version (see the firmware profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutParams {
    pub flash_start: u32,
    pub flash_length: u32,
    pub ram_start: u32,
    pub ram_length: u32,
    /// Address of the userland function table (`eadk_display_draw_string` is read from it).
    pub trampoline_address: u32,
}

impl LayoutParams {
    pub fn flash_end(&self) -> u64 {
        u64::from(self.flash_start) + u64::from(self.flash_length)
    }

    pub fn ram_end(&self) -> u64 {
        u64::from(self.ram_start) + u64::from(self.ram_length)
    }
}

/// Linking settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LinkOptions {
    /// Limits for reading the ELF file.
    pub limits: Limits,
    /// Also provide the functions that `eadk.h` declares but the official firmware does not offer
    /// (battery, USB). Off by default: a real device would refuse these applications.
    pub extended_runtime: bool,
}

/// Where a section comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The application's `.nwa` file.
    App,
    /// The EADK runtime built by nwasabi.
    Runtime,
    /// The external data provided with the application.
    ExternalData,
}

/// Role of a section in the image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionClass {
    /// Application header, name, icon, API level.
    Header,
    Text,
    Rodata,
    Data,
    Bss,
    /// Common variables (`COMMON`), placed with `.bss`.
    Common,
}

/// A section of the application, as placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedSection {
    pub name: String,
    pub origin: Origin,
    pub class: SectionClass,
    /// Run-time address.
    pub address: u32,
    /// Flash address of the initial copy (none for `.bss`).
    pub flash_address: Option<u32>,
    pub size: u32,
    pub alignment: u32,
}

/// A symbol of the final image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedSymbol {
    pub name: String,
    pub address: u32,
    pub size: u32,
    pub kind: SymbolKind,
    pub origin: Origin,
}

/// A memory area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub address: u32,
    pub size: u32,
}

/// The `.data` section: copied from flash to RAM by `_start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataSegment {
    /// RAM address.
    pub address: u32,
    /// Flash address of the initial copy.
    pub flash_address: u32,
    pub size: u32,
}

/// Note that does not prevent linking but deserves attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkWarning {
    /// The size written in the application header does not cover the `.data` image: if it
    /// crosses a sector boundary, the system looks for the next application in the wrong
    /// place (a flaw of the official format, reproduced as is).
    AppSizeMismatch {
        system_next_offset: u32,
        installed_next_offset: u32,
    },
}

/// Result of linking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedApp {
    /// Application name (`.rodata.eadk_app_name`).
    pub name: String,
    pub api_level: u32,
    /// Raw icon, in NWI format.
    pub icon: Vec<u8>,
    /// Address of the start of the image in flash.
    pub flash_start: u32,
    /// Flash content from `flash_start` (header, code, constants, copy of `.data`).
    pub flash: Vec<u8>,
    /// Address of `_start`, bit 0 set (Thumb).
    pub entry: u32,
    /// End of the code and constants (`_eadk_app_end`), value written in the application header.
    pub app_end: u32,
    pub data: DataSegment,
    pub bss: Region,
    /// Heap: from the end of `.bss` to the end of the reserved RAM.
    pub heap: Region,
    pub sections: Vec<PlacedSection>,
    pub symbols: Vec<LinkedSymbol>,
    /// Debug information of the application (`.debug_*` sections), relocations applied: the addresses
    /// they contain are those of the final image. Empty if the application has none.
    pub debug: Vec<DebugSection>,
    pub warnings: Vec<LinkWarning>,
}

/// A `.debug_*` section of the application, ready to be read (final addresses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugSection {
    pub name: String,
    pub data: Vec<u8>,
}

impl LinkedApp {
    /// Size taken in flash once the application is installed: the flashing tool pads
    /// up to the next sector, and adds a whole sector when the size is already aligned.
    pub fn installed_size(&self) -> u32 {
        let len = self.flash.len() as u32;
        len + (APP_SECTOR_SIZE - len % APP_SECTOR_SIZE)
    }
}

/// Links an application.
///
/// - `nwa`: the content of the `.nwa` file;
/// - `external_data`: the external data, if the application asks for it (`eadk_external_data`);
/// - `layout`: flash and RAM areas reserved for applications.
pub fn link(
    nwa: &[u8],
    external_data: Option<&[u8]>,
    layout: &LayoutParams,
    options: &LinkOptions,
) -> Result<LinkedApp, LinkError> {
    let runtime_bytes = runtime::build_runtime(options.extended_runtime);
    let data_bytes = external_data.map(runtime::build_external_data);

    // Order matters: with multiple definitions, the first one wins (the runtime first,
    // like `eadk.o` before the application in the official flashing tool).
    let mut objects = vec![
        linker::Obj {
            origin: Origin::Runtime,
            elf: ElfObject::parse(&runtime_bytes, &options.limits)?,
        },
        linker::Obj {
            origin: Origin::App,
            elf: ElfObject::parse(nwa, &options.limits)?,
        },
    ];
    if let Some(bytes) = &data_bytes {
        objects.push(linker::Obj {
            origin: Origin::ExternalData,
            elf: ElfObject::parse(bytes, &options.limits)?,
        });
    }
    linker::run(&objects, layout)
}
