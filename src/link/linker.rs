//! Core of the linker: symbols, removal of unused sections, placement,
//! relocations and assembly of the image.

use std::collections::{HashMap, HashSet};

use super::relocate::{self, Target};
use super::runtime::linker_symbols as ls;
use super::{
    APP_SECTOR_SIZE, DataSegment, DebugSection, LayoutParams, LinkError, LinkWarning, LinkedApp,
    LinkedSymbol, Origin, PlacedSection, Region, SectionClass,
};
use crate::elf::{
    ElfObject, R_ARM_ABS32, R_ARM_NONE, R_ARM_TARGET1, SHF_TLS, SHT_ARM_EXIDX, Section, Symbol,
    SymbolBind, SymbolKind, SymbolSection,
};

/// An ELF object given as input to the linker.
pub(super) struct Obj<'a> {
    pub origin: Origin,
    pub elf: ElfObject<'a>,
}

/// (object index, section index)
type SecId = (usize, usize);

/// (object index, symbol index)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SymRef {
    obj: usize,
    index: usize,
}

const MAGIC: u32 = 0xdec0_beba;
const HEADER_SIZE: u32 = 32;
const API_LEVEL_SECTION: &str = ".rodata.eadk_api_level";
const NAME_SECTION: &str = ".rodata.eadk_app_name";
const ICON_SECTION: &str = ".rodata.eadk_app_icon";

/// Symbols that the linker script defines itself.
const LINKER_SYMBOLS: [&str; 9] = [
    ls::TRAMPOLINE,
    ls::HEAP_START,
    ls::HEAP_END,
    ls::DATA_START_FLASH,
    ls::DATA_START_RAM,
    ls::DATA_END_RAM,
    ls::BSS_START_RAM,
    ls::BSS_END_RAM,
    ls::APP_END,
];

// === 1. Symbol resolution ===

/// How a symbol used by a relocation is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Resolved {
    /// Defined in an object (the one that uses it or another).
    Def(SymRef),
    /// Defined by the linker (addresses of `.data`, of the heap...).
    Linker,
    /// Weak and defined nowhere: is 0.
    UndefinedWeak,
    /// Defined nowhere: an error if anyone really uses it.
    Undefined,
}

/// Strength of a definition: a strong symbol wins over a weak one, which wins over a common one.
fn rank(sym: &Symbol) -> u8 {
    match (sym.section, sym.bind) {
        (SymbolSection::Common, _) => 0,
        (_, SymbolBind::Weak) => 1,
        _ => 2,
    }
}

/// Table of global definitions. With equal strength, the first definition wins
/// (equivalent of `--allow-multiple-definition`).
fn build_globals<'a>(objects: &'a [Obj<'_>]) -> HashMap<&'a str, SymRef> {
    let mut globals: HashMap<&str, SymRef> = HashMap::new();
    for (o, obj) in objects.iter().enumerate() {
        for (i, sym) in obj.elf.symbols.iter().enumerate().skip(1) {
            let global = matches!(sym.bind, SymbolBind::Global | SymbolBind::Weak);
            if !global || !sym.is_defined() || sym.name.is_empty() {
                continue;
            }
            if matches!(sym.kind, SymbolKind::Section | SymbolKind::File) {
                continue;
            }
            let new = SymRef { obj: o, index: i };
            match globals.get(sym.name.as_str()) {
                None => {
                    globals.insert(&sym.name, new);
                }
                Some(old) => {
                    let old_sym = &objects[old.obj].elf.symbols[old.index];
                    let better = rank(sym) > rank(old_sym)
                        || (rank(sym) == 0 && rank(old_sym) == 0 && sym.size > old_sym.size);
                    if better {
                        globals.insert(&sym.name, new);
                    }
                }
            }
        }
    }
    globals
}

fn resolve(objects: &[Obj<'_>], globals: &HashMap<&str, SymRef>, r: SymRef) -> Resolved {
    let sym = &objects[r.obj].elf.symbols[r.index];
    if sym.bind == SymbolBind::Local {
        return Resolved::Def(r);
    }
    if let Some(def) = globals.get(sym.name.as_str()) {
        return Resolved::Def(*def);
    }
    if LINKER_SYMBOLS.contains(&sym.name.as_str()) {
        return Resolved::Linker;
    }
    if sym.is_weak() {
        Resolved::UndefinedWeak
    } else {
        Resolved::Undefined
    }
}

// === 2. Removal of unused sections ===

/// Result of the search for useful sections.
struct Reachability {
    /// `live[o][s]` is true for the sections to keep.
    live: Vec<Vec<bool>>,
    /// Common variables (`COMMON`) actually used, by name.
    commons: HashSet<String>,
}

struct Context<'a, 'b> {
    objects: &'a [Obj<'b>],
    globals: HashMap<&'a str, SymRef>,
}

impl Context<'_, '_> {
    fn resolve(&self, r: SymRef) -> Resolved {
        resolve(self.objects, &self.globals, r)
    }

    /// Marks `start` and everything it references.
    fn mark(&self, reach: &mut Reachability, start: SecId) {
        let mut pending = vec![start];
        while let Some((o, s)) = pending.pop() {
            if reach.live[o][s] || !self.objects[o].elf.sections[s].is_alloc() {
                continue;
            }
            reach.live[o][s] = true;
            // `NONE` relocations change nothing in the content but count as
            // dependencies (this is how an exception table keeps its routine).
            for reloc in self.objects[o].elf.relocations(s) {
                let target = SymRef {
                    obj: o,
                    index: reloc.symbol as usize,
                };
                if let Resolved::Def(def) = self.resolve(target) {
                    let sym = &self.objects[def.obj].elf.symbols[def.index];
                    match sym.section {
                        SymbolSection::Section(next) => pending.push((def.obj, next)),
                        SymbolSection::Common => {
                            reach.commons.insert(sym.name.clone());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn reachability(&self, roots: &[SecId]) -> Reachability {
        let mut reach = Reachability {
            live: self
                .objects
                .iter()
                .map(|o| vec![false; o.elf.sections.len()])
                .collect(),
            commons: HashSet::new(),
        };
        for &root in roots {
            self.mark(&mut reach, root);
        }
        // The unwind tables (`.ARM.exidx`) are kept with the code they describe:
        // they point to routines (`__aeabi_unwind_cpp_pr0`...) that the official linker
        // therefore keeps too. The tables themselves are not placed (see `classify`).
        loop {
            let mut changed = false;
            for (o, obj) in self.objects.iter().enumerate() {
                for (s, section) in obj.elf.sections.iter().enumerate() {
                    if section.kind == SHT_ARM_EXIDX
                        && !reach.live[o][s]
                        && reach.live[o]
                            .get(section.link as usize)
                            .copied()
                            .unwrap_or(false)
                    {
                        self.mark(&mut reach, (o, s));
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        reach
    }
}

// === 3. Placement in flash and RAM ===

/// Where a section of the image goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Class {
    ApiLevel,
    Name,
    Icon,
    Text,
    Rodata,
    Data,
    Bss,
}

impl Class {
    fn public(self) -> SectionClass {
        match self {
            Self::ApiLevel | Self::Name | Self::Icon => SectionClass::Header,
            Self::Text => SectionClass::Text,
            Self::Rodata => SectionClass::Rodata,
            Self::Data => SectionClass::Data,
            Self::Bss => SectionClass::Bss,
        }
    }
}

/// Family of a section from its name, as a linker script would do:
/// `.text` and `.text.*` go to the code, `.rodata*` to the constants, etc.
fn named_class(name: &str) -> Option<(Class, u8)> {
    for (class, base) in [
        (Class::Text, ".text"),
        (Class::Rodata, ".rodata"),
        (Class::Data, ".data"),
        (Class::Bss, ".bss"),
    ] {
        if name == base {
            return Some((class, 0));
        }
        if name
            .strip_prefix(base)
            .is_some_and(|rest| rest.starts_with('.'))
        {
            return Some((class, 1));
        }
    }
    None
}

/// Class and rank of a section; `None` for a section that takes no memory.
///
/// The rank reproduces the linker script order: first the sections named exactly
/// `.text`, then `.text.*`, then the other sections of the same kind (orphans).
fn classify(section: &Section) -> Result<Option<(Class, u8)>, LinkError> {
    if !section.is_alloc() {
        return Ok(None);
    }
    if section.flags & SHF_TLS != 0 {
        return Err(LinkError::Unsupported("thread-local sections (TLS)"));
    }
    let special = match section.name.as_str() {
        API_LEVEL_SECTION => Some(Class::ApiLevel),
        NAME_SECTION => Some(Class::Name),
        ICON_SECTION => Some(Class::Icon),
        _ => None,
    };
    if let Some(class) = special {
        return Ok(Some((class, 0)));
    }
    // Stack unwind tables (C++ exceptions): the official linker builds them
    // but nobody reads them on Epsilon; they are not placed.
    if section.kind == SHT_ARM_EXIDX || section.name.starts_with(".ARM.extab") {
        return Ok(None);
    }
    if let Some(found) = named_class(&section.name) {
        return Ok(Some(found));
    }
    let class = if section.is_executable() {
        Class::Text
    } else if section.is_nobits() {
        Class::Bss
    } else if section.is_writable() {
        Class::Data
    } else {
        Class::Rodata
    };
    Ok(Some((class, 2)))
}

fn align_up(value: u64, alignment: u32) -> u64 {
    let a = u64::from(alignment.max(1));
    value.div_ceil(a) * a
}

#[derive(Debug, Clone, Copy)]
struct Placement {
    /// Run-time address.
    vma: u32,
    /// Address of the copy in flash (none for `.bss`).
    flash: Option<u32>,
    class: Class,
}

/// Result of the placement.
struct Layout {
    placements: HashMap<SecId, Placement>,
    /// Values of the symbols defined by the linker.
    symbols: HashMap<&'static str, u32>,
    /// Address of the common variables.
    commons: HashMap<String, u32>,
    sections: Vec<PlacedSection>,
    /// Length of the image in flash, in bytes from `flash_start`.
    image_len: u32,
    app_end: u32,
    data: DataSegment,
    bss: Region,
    heap: Region,
}

struct Placer<'a, 'b> {
    objects: &'a [Obj<'b>],
}

impl Placer<'_, '_> {
    fn section(&self, (o, s): SecId) -> &Section {
        &self.objects[o].elf.sections[s]
    }

    /// Places sections one after another, starting at `cursor`. The group starts at the
    /// strictest alignment of its members (at least `min_align`); each section keeps its own.
    /// Returns the address of each one, leaving `cursor` at the end; does nothing if there are none.
    fn place(&self, cursor: &mut u64, ids: &[SecId], min_align: u32) -> Vec<u64> {
        if ids.is_empty() {
            return Vec::new();
        }
        let group_align = ids
            .iter()
            .map(|&id| self.section(id).alignment())
            .fold(min_align, u32::max);
        let mut at = align_up(*cursor, group_align);
        let mut addresses = Vec::with_capacity(ids.len());
        for &id in ids {
            let section = self.section(id);
            at = align_up(at, section.alignment());
            addresses.push(at);
            at += u64::from(section.size);
        }
        *cursor = at;
        addresses
    }

    fn group_align(&self, ids: &[SecId], min_align: u32) -> u32 {
        ids.iter()
            .map(|&id| self.section(id).alignment())
            .fold(min_align, u32::max)
    }
}

fn to_u32(value: u64) -> u32 {
    u32::try_from(value).expect("address checked against the size of the areas")
}

fn layout(
    objects: &[Obj<'_>],
    reach: &Reachability,
    params: &LayoutParams,
) -> Result<Layout, LinkError> {
    // Live sections, classified then sorted in linker script order.
    let mut groups: HashMap<Class, Vec<(u8, SecId)>> = HashMap::new();
    for (o, obj) in objects.iter().enumerate() {
        for (s, section) in obj.elf.sections.iter().enumerate() {
            if reach.live[o][s]
                && let Some((class, rank)) = classify(section)?
            {
                groups.entry(class).or_default().push((rank, (o, s)));
            }
        }
    }
    let mut ids_of = |class: Class| -> Vec<SecId> {
        let mut list = groups.remove(&class).unwrap_or_default();
        list.sort();
        list.into_iter().map(|(_, id)| id).collect()
    };
    let api = ids_of(Class::ApiLevel);
    let names = ids_of(Class::Name);
    let icons = ids_of(Class::Icon);
    let text = ids_of(Class::Text);
    let rodata = ids_of(Class::Rodata);
    let data = ids_of(Class::Data);
    let bss = ids_of(Class::Bss);

    let placer = Placer { objects };
    let flash_start = u64::from(params.flash_start);
    let mut placements: HashMap<SecId, Placement> = HashMap::new();
    let mut sections: Vec<PlacedSection> = Vec::new();
    let mut flash_cursor = flash_start;
    let mut image_end = flash_start;

    let record = |placements: &mut HashMap<SecId, Placement>,
                  sections: &mut Vec<PlacedSection>,
                  id: SecId,
                  class: Class,
                  vma: u64,
                  flash: Option<u64>| {
        let section = &objects[id.0].elf.sections[id.1];
        placements.insert(
            id,
            Placement {
                vma: to_u32(vma),
                flash: flash.map(to_u32),
                class,
            },
        );
        sections.push(PlacedSection {
            name: section.name.clone(),
            origin: objects[id.0].origin,
            class: class.public(),
            address: to_u32(vma),
            flash_address: flash.map(to_u32),
            size: section.size,
            alignment: section.alignment(),
        });
    };

    // Application header: 32 bytes, including the API level (4 bytes) right after the magic.
    let [api_id] = api[..] else {
        return Err(match api.first() {
            None => LinkError::MissingSection(API_LEVEL_SECTION),
            Some(&id) => LinkError::InvalidApiLevel {
                size: placer.section(id).size,
            },
        });
    };
    if placer.section(api_id).size != 4 {
        return Err(LinkError::InvalidApiLevel {
            size: placer.section(api_id).size,
        });
    }
    if names.is_empty() {
        return Err(LinkError::MissingSection(NAME_SECTION));
    }
    if icons.is_empty() {
        return Err(LinkError::MissingSection(ICON_SECTION));
    }
    record(
        &mut placements,
        &mut sections,
        api_id,
        Class::ApiLevel,
        flash_start + 4,
        Some(flash_start + 4),
    );
    flash_cursor += u64::from(HEADER_SIZE);

    for (class, ids) in [(Class::Name, &names), (Class::Icon, &icons)] {
        let addresses = placer.place(&mut flash_cursor, ids, 1);
        for (&id, &at) in ids.iter().zip(&addresses) {
            record(&mut placements, &mut sections, id, class, at, Some(at));
        }
    }
    // Code then constants: everything is loaded from flash.
    let mut app_end = flash_cursor;
    for (class, ids) in [(Class::Text, &text), (Class::Rodata, &rodata)] {
        let addresses = placer.place(&mut flash_cursor, ids, 1);
        for (&id, &at) in ids.iter().zip(&addresses) {
            record(&mut placements, &mut sections, id, class, at, Some(at));
        }
        if class == Class::Rodata {
            app_end = flash_cursor;
        }
    }
    image_end = image_end.max(flash_cursor);

    // .data: runs in RAM, initial copy in flash right after the rest.
    let data_align = placer.group_align(&data, 4);
    // The initial copy follows the rest directly, without alignment (like `AT>FLASH` in the linker
    // script): `_start` copies it byte by byte.
    let data_flash = flash_cursor;
    let data_ram = align_up(u64::from(params.ram_start), data_align);
    let mut ram_cursor = data_ram;
    let addresses = placer.place(&mut ram_cursor, &data, 4);
    for (&id, &at) in data.iter().zip(&addresses) {
        record(
            &mut placements,
            &mut sections,
            id,
            Class::Data,
            at,
            Some(data_flash + (at - data_ram)),
        );
    }
    let data_end = ram_cursor;
    let data_size = data_end - data_ram;
    if data_size > 0 {
        image_end = image_end.max(data_flash + data_size);
    }

    // .bss then common variables: in RAM only.
    let bss_align = placer.group_align(&bss, 4);
    let bss_start = align_up(data_end, bss_align);
    ram_cursor = bss_start;
    let addresses = placer.place(&mut ram_cursor, &bss, 4);
    for (&id, &at) in bss.iter().zip(&addresses) {
        record(&mut placements, &mut sections, id, Class::Bss, at, None);
    }
    // The linker script has no `COMMON`: these variables are placed after `.bss`, so outside
    // the area that `_start` zeroes (observed behavior of the official tool).
    let bss_end = ram_cursor;
    let mut commons: HashMap<String, u32> = HashMap::new();
    let mut common_defs: Vec<(&str, u32, u32, Origin)> = Vec::new(); // name, size, alignment, origin
    for obj in objects {
        for sym in &obj.elf.symbols {
            if sym.section == SymbolSection::Common && reach.commons.contains(&sym.name) {
                match common_defs.iter_mut().find(|c| c.0 == sym.name) {
                    Some(c) => {
                        c.1 = c.1.max(sym.size);
                        c.2 = c.2.max(sym.value);
                    }
                    None => common_defs.push((&sym.name, sym.size, sym.value, obj.origin)),
                }
            }
        }
    }
    for (name, size, alignment, origin) in common_defs {
        let at = align_up(ram_cursor, alignment);
        commons.insert(name.to_owned(), to_u32(at));
        sections.push(PlacedSection {
            name: name.to_owned(),
            origin,
            class: SectionClass::Common,
            address: to_u32(at),
            flash_address: None,
            size,
            alignment: alignment.max(1),
        });
        ram_cursor = at + u64::from(size);
    }
    let commons_end = ram_cursor;

    // Capacity checks.
    if image_end > params.flash_end() {
        return Err(LinkError::FlashOverflow {
            needed: image_end - flash_start,
            available: params.flash_length,
        });
    }
    if commons_end > params.ram_end() {
        return Err(LinkError::RamOverflow {
            needed: commons_end - u64::from(params.ram_start),
            available: params.ram_length,
        });
    }
    let heap_start = commons_end;
    let heap_end = params.ram_end();

    let symbols = HashMap::from([
        (ls::TRAMPOLINE, params.trampoline_address),
        (ls::HEAP_START, to_u32(heap_start)),
        (ls::HEAP_END, to_u32(heap_end)),
        (ls::DATA_START_FLASH, to_u32(data_flash)),
        (ls::DATA_START_RAM, to_u32(data_ram)),
        (ls::DATA_END_RAM, to_u32(data_end)),
        (ls::BSS_START_RAM, to_u32(bss_start)),
        (ls::BSS_END_RAM, to_u32(bss_end)),
        (ls::APP_END, to_u32(app_end)),
    ]);
    Ok(Layout {
        placements,
        symbols,
        commons,
        sections,
        image_len: to_u32(image_end - flash_start),
        app_end: to_u32(app_end),
        data: DataSegment {
            address: to_u32(data_ram),
            flash_address: to_u32(data_flash),
            size: to_u32(data_size),
        },
        bss: Region {
            address: to_u32(bss_start),
            size: to_u32(bss_end - bss_start),
        },
        heap: Region {
            address: to_u32(heap_start),
            size: to_u32(heap_end - heap_start),
        },
    })
}

// === 4. Relocations and assembly of the image ===

/// Readable name of a symbol for an error message (a section symbol has no name).
fn display_name(objects: &[Obj<'_>], r: SymRef) -> String {
    let sym = &objects[r.obj].elf.symbols[r.index];
    match (sym.name.as_str(), sym.section) {
        ("", SymbolSection::Section(s)) => objects[r.obj].elf.sections[s].name.clone(),
        (name, _) => name.to_owned(),
    }
}

struct Linked<'a, 'b> {
    ctx: &'a Context<'a, 'b>,
    layout: &'a Layout,
}

impl Linked<'_, '_> {
    /// Address and kind of what a relocation targets, seen from section `from`.
    fn target(&self, from: SecId, r: SymRef) -> Result<Target, LinkError> {
        let objects = self.ctx.objects;
        let referenced_from = || objects[from.0].elf.sections[from.1].name.clone();
        match self.ctx.resolve(r) {
            Resolved::UndefinedWeak => Ok(Target {
                address: 0,
                thumb: false,
                weak_undefined: true,
            }),
            Resolved::Undefined => {
                let name = display_name(objects, r);
                if name == ls::EXTERNAL_DATA_START || name == ls::EXTERNAL_DATA_SIZE {
                    return Err(LinkError::MissingExternalData);
                }
                Err(LinkError::UndefinedSymbol {
                    name,
                    referenced_from: referenced_from(),
                })
            }
            Resolved::Linker => {
                let name = &objects[r.obj].elf.symbols[r.index].name;
                let address = self.layout.symbols[name.as_str()];
                Ok(Target {
                    address,
                    thumb: false,
                    weak_undefined: false,
                })
            }
            Resolved::Def(def) => {
                let sym = &objects[def.obj].elf.symbols[def.index];
                let address = match sym.section {
                    SymbolSection::Absolute => sym.value,
                    SymbolSection::Common => self.layout.commons[sym.name.as_str()],
                    SymbolSection::Section(s) => {
                        let placement =
                            self.layout.placements.get(&(def.obj, s)).ok_or_else(|| {
                                LinkError::DiscardedSection {
                                    symbol: display_name(objects, def),
                                    section: objects[def.obj].elf.sections[s].name.clone(),
                                }
                            })?;
                        placement.vma.wrapping_add(sym.value)
                    }
                    SymbolSection::Undefined => 0,
                };
                Ok(Target {
                    address,
                    thumb: sym.is_thumb_function(),
                    weak_undefined: false,
                })
            }
        }
    }
}

/// Links the objects: removal of unused sections, placement, relocations, header.
pub(super) fn run(objects: &[Obj<'_>], params: &LayoutParams) -> Result<LinkedApp, LinkError> {
    let ctx = Context {
        objects,
        globals: build_globals(objects),
    };

    // Roots: the entry point `_start` and the three sections the application header reads.
    let mut roots: Vec<SecId> = Vec::new();
    let start = ctx.globals.get("_start").copied();
    match start.and_then(|r| match objects[r.obj].elf.symbols[r.index].section {
        SymbolSection::Section(s) => Some((r.obj, s)),
        _ => None,
    }) {
        Some(id) => roots.push(id),
        None => return Err(LinkError::MissingSection("_start")),
    }
    for (o, obj) in objects.iter().enumerate() {
        for (s, section) in obj.elf.sections.iter().enumerate() {
            if matches!(
                section.name.as_str(),
                API_LEVEL_SECTION | NAME_SECTION | ICON_SECTION
            ) {
                roots.push((o, s));
            }
        }
    }
    let reach = ctx.reachability(&roots);
    let layout = layout(objects, &reach, params)?;
    let linked = Linked {
        ctx: &ctx,
        layout: &layout,
    };

    // Flash image: the content of each placed section is copied into it, relocations applied.
    let mut image = vec![0u8; layout.image_len as usize];
    for (&(o, s), placement) in &layout.placements {
        let elf = &objects[o].elf;
        let section = &elf.sections[s];
        let Some(flash) = placement.flash else {
            continue;
        };
        let mut bytes = elf.section_data(s).to_vec();
        for reloc in elf.relocations(s) {
            if reloc.kind == R_ARM_NONE {
                continue;
            }
            let r = SymRef {
                obj: o,
                index: reloc.symbol as usize,
            };
            let target = linked.target((o, s), r)?;
            let place = placement.vma.wrapping_add(reloc.offset);
            relocate::apply(reloc.kind, &mut bytes, reloc.offset, place, target).map_err(
                |error| LinkError::Relocation {
                    section: section.name.clone(),
                    offset: reloc.offset,
                    symbol: display_name(objects, r),
                    error,
                },
            )?;
        }
        let start = (flash - params.flash_start) as usize;
        image[start..start + bytes.len()].copy_from_slice(&bytes);
    }

    // Application header (32 bytes): magic, API level, offsets, size, magic.
    let start_ref = start.expect("_start checked above");
    let entry = linked.target(roots[0], start_ref)?.address;
    let first_of = |class: Class| -> SecId {
        layout
            .placements
            .iter()
            .filter(|(_, p)| p.class == class)
            .map(|(&id, p)| (p.vma, id))
            .min()
            .map(|(_, id)| id)
            .expect("header section checked by the placement")
    };
    let offset_in_flash = |address: u32| address - params.flash_start;
    let name_id = first_of(Class::Name);
    let icon_id = first_of(Class::Icon);
    let header: [u32; 8] = {
        let mut words = [0u32; 8];
        words[0] = MAGIC;
        words[1] = u32::from_le_bytes(image[4..8].try_into().expect("4 bytes"));
        words[2] = offset_in_flash(layout.placements[&name_id].vma);
        words[3] = objects[icon_id.0].elf.sections[icon_id.1].size;
        words[4] = offset_in_flash(layout.placements[&icon_id].vma);
        // The GNU linker script reads the address of `_start` without its Thumb bit: even offset.
        words[5] = offset_in_flash(entry & !1);
        words[6] = offset_in_flash(layout.app_end);
        words[7] = MAGIC;
        words
    };
    for (i, word) in header.iter().enumerate() {
        if i != 1 {
            image[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
        }
    }

    // Readable information: name, icon, symbols.
    let name_bytes = objects[name_id.0].elf.section_data(name_id.1);
    let name_end = name_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(name_bytes.len());
    let name = String::from_utf8_lossy(&name_bytes[..name_end]).into_owned();
    let icon = objects[icon_id.0].elf.section_data(icon_id.1).to_vec();

    let mut symbols = Vec::new();
    for (o, obj) in objects.iter().enumerate() {
        for sym in obj.elf.symbols.iter().skip(1) {
            if sym.name.is_empty()
                || sym.name.starts_with('$')
                || matches!(sym.kind, SymbolKind::Section | SymbolKind::File)
            {
                continue;
            }
            let address = match sym.section {
                SymbolSection::Section(s) => match layout.placements.get(&(o, s)) {
                    Some(p) => p.vma.wrapping_add(sym.value),
                    None => continue,
                },
                SymbolSection::Common => match layout.commons.get(&sym.name) {
                    Some(&a) => a,
                    None => continue,
                },
                _ => continue,
            };
            symbols.push(LinkedSymbol {
                name: sym.name.clone(),
                address,
                size: sym.size,
                kind: sym.kind,
                origin: obj.origin,
            });
        }
    }

    // The system finds the next application from the header size; the flashing tool
    // places the next one from the real size of the image. If they differ, warn.
    let mut warnings = Vec::new();
    let system_next = align_up(u64::from(offset_in_flash(layout.app_end)), APP_SECTOR_SIZE);
    let len = u64::from(layout.image_len);
    let installed_next = len + (u64::from(APP_SECTOR_SIZE) - len % u64::from(APP_SECTOR_SIZE));
    if system_next != installed_next {
        warnings.push(LinkWarning::AppSizeMismatch {
            system_next_offset: to_u32(system_next),
            installed_next_offset: to_u32(installed_next),
        });
    }

    let debug = debug_sections(objects, &layout);

    let api_level = header[1];
    Ok(LinkedApp {
        name,
        api_level,
        icon,
        flash_start: params.flash_start,
        flash: image,
        entry: entry | 1,
        app_end: layout.app_end,
        data: layout.data,
        bss: layout.bss,
        heap: layout.heap,
        sections: layout.sections,
        symbols,
        debug,
        warnings,
    })
}

/// The `.debug_*` sections of the application's objects, with their relocations applied.
///
/// These sections do not go in the image: they have no address. A relocation that targets code
/// gets its final address; one that targets another debug section is an offset in
/// that section; one that targets code removed at link time is 0 (the DWARF reader then
/// ignores the function). The Thumb bit of functions is not added: DWARF gives even addresses.
fn debug_sections(objects: &[Obj<'_>], layout: &Layout) -> Vec<DebugSection> {
    let mut out: Vec<DebugSection> = Vec::new();
    for (o, obj) in objects.iter().enumerate() {
        if obj.origin != Origin::App {
            continue;
        }
        let elf = &obj.elf;
        for (s, section) in elf.sections.iter().enumerate() {
            if !section.name.starts_with(".debug_") || section.is_alloc() {
                continue;
            }
            let mut bytes = elf.section_data(s).to_vec();
            for reloc in elf.relocations(s) {
                let Some(sym) = elf.symbols.get(reloc.symbol as usize) else {
                    continue;
                };
                // `discarded`: the targeted code was removed at link time.
                let (base, discarded) = match sym.section {
                    SymbolSection::Absolute => (sym.value, false),
                    SymbolSection::Section(target) => {
                        if elf.sections[target].name.starts_with(".debug_") {
                            (sym.value, false)
                        } else {
                            match layout.placements.get(&(o, target)) {
                                Some(p) => (p.vma.wrapping_add(sym.value), false),
                                None => (0, true),
                            }
                        }
                    }
                    _ => (0, false),
                };
                let at = reloc.offset as usize;
                let Some(slot) = bytes.get_mut(at..at + 4) else {
                    continue;
                };
                let addend = u32::from_le_bytes(slot.try_into().expect("4 bytes"));
                let value = match reloc.kind {
                    R_ARM_ABS32 | R_ARM_TARGET1 => base.wrapping_add(addend),
                    _ => continue,
                };
                // Removed code stays at zero; a Thumb function address does not carry its bit 0.
                let value = if discarded {
                    0
                } else {
                    value & !u32::from(sym.is_thumb_function())
                };
                slot.copy_from_slice(&value.to_le_bytes());
            }
            // Several objects: they are concatenated (offsets are only valid for a single application object).
            match out.iter_mut().find(|d| d.name == section.name) {
                Some(existing) => existing.data.extend_from_slice(&bytes),
                None => out.push(DebugSection {
                    name: section.name.clone(),
                    data: bytes,
                }),
            }
        }
    }
    out
}
