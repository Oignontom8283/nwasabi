//! Source-level debug information (DWARF): lines, functions, variables, types, stack.
//!
//! It comes from the `.debug_*` sections of the `.nwa`, which linking returns with the final addresses
//! (see `LinkedApp::debug`). This module reads them once, into simple structures; queries
//! (address -> line, line -> addresses, variables visible at an address, call stack) no longer need `gimli`.

mod eval;
mod expr;
mod parse;
mod types;
mod unwind;

pub use eval::{CallArg, CallResult, Context, Place, Target, Value, ValueKind, locate, read_value};
pub use expr::{EvalError, evaluate};
pub use unwind::Frame;

use std::sync::Arc;

pub type TypeId = usize;

/// A row of the line table: from `address`, the code comes from `file`:`line`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineRow {
    pub address: u32,
    pub file: u32,
    pub line: u32,
    pub column: u32,
    /// Start of a source statement: this is where a line breakpoint is set.
    pub is_stmt: bool,
    /// End of a sequence: `address` is the first address after the code.
    pub end_sequence: bool,
}

/// Where a variable is: one DWARF expression, or several depending on the address (optimized variable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    None,
    Expr(Vec<u8>),
    /// `(start, end, expression)`: valid for `start <= pc < end`.
    List(Vec<(u32, u32, Vec<u8>)>),
}

impl Location {
    /// The expression valid at `pc`.
    pub fn at(&self, pc: u32) -> Option<&[u8]> {
        match self {
            Self::None => None,
            Self::Expr(e) => Some(e),
            Self::List(list) => list
                .iter()
                .find(|(lo, hi, _)| *lo <= pc && pc < *hi)
                .map(|(_, _, e)| e.as_slice()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub ty: Option<TypeId>,
    pub location: Location,
    pub file: u32,
    pub line: u32,
    pub is_param: bool,
    /// The full name of a C++ or Rust global variable (`shapes::Shape::counter`, `main::GLOBAL_TOTAL`), taken from its symbol.
    pub qualified: Option<String>,
    /// Value known at compile time (`DW_AT_const_value`), if the variable has no location.
    pub const_value: Option<i64>,
}

/// A code block `{ … }`: its variables are only visible within its addresses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scope {
    pub ranges: Vec<(u32, u32)>,
    pub vars: Vec<Variable>,
    pub children: Vec<Scope>,
}

impl Scope {
    fn contains(&self, pc: u32) -> bool {
        self.ranges.iter().any(|(lo, hi)| *lo <= pc && pc < *hi)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: String,
    pub low: u32,
    pub high: u32,
    pub file: u32,
    pub line: u32,
    pub params: Vec<Variable>,
    /// The local variables (and the nested blocks).
    pub body: Scope,
    /// Expression that gives the base address of the variables (`DW_AT_frame_base`).
    pub frame_base: Option<Vec<u8>>,
    pub ret: Option<TypeId>,
    pub external: bool,
    /// The full name of a C++ or Rust function (`Chunk::generate`, `numcraft::world::Chunk::generate`), taken from its symbol.
    pub qualified: Option<String>,
}

impl Function {
    /// The name to display: the full one if known.
    pub fn display_name(&self) -> &str {
        self.qualified.as_deref().unwrap_or(&self.name)
    }

    /// Does this function have this name? (the full name, or its end: `generate` or `Chunk::generate`)
    pub fn is_named(&self, wanted: &str) -> bool {
        self.name == wanted
            || self
                .qualified
                .as_deref()
                .is_some_and(|q| q == wanted || q.ends_with(&format!("::{wanted}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Signed,
    Unsigned,
    Float,
    Bool,
    SignedChar,
    UnsignedChar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub ty: TypeId,
    pub offset: u32,
    /// Bit field: size and position (from the least significant bit of the word starting at `offset`).
    pub bits: Option<(u8, u8)>,
    /// A base class (C++ inheritance): the field has the name of the base and contains its own fields.
    pub base: bool,
}

/// A member function of a class or a struct (C++ and Rust).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    pub name: String,
    /// The symbol name (mangled): the function's address is derived from it.
    pub linkage: Option<String>,
    /// Slot in the virtual function table, for a dynamic call.
    pub virtual_slot: Option<u32>,
    /// Number of parameters without `this`.
    pub params: usize,
    pub is_static: bool,
    pub ret: Option<TypeId>,
}

/// The variants of a Rust enum (or a tagged union): the tag says which one is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantPart {
    pub discr_offset: u32,
    pub discr_size: u32,
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    /// The tag value; `None`: the default variant (the other values).
    pub discr: Option<i64>,
    pub name: String,
    /// The type that describes the variant's fields, and its position in the enum.
    pub ty: TypeId,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    Unknown,
    Void,
    Base(Encoding),
    Pointer(Option<TypeId>),
    Struct {
        fields: Vec<Field>,
        union: bool,
        methods: Vec<Method>,
        variants: Option<VariantPart>,
    },
    /// A C++ or Rust reference (`int &`, `&T`): a pointer that is always followed.
    Reference(Option<TypeId>),
    Array {
        elem: TypeId,
        counts: Vec<Option<u32>>,
    },
    Enum {
        variants: Vec<(String, i64)>,
        under: Option<TypeId>,
    },
    Typedef(Option<TypeId>),
    Const(Option<TypeId>),
    Volatile(Option<TypeId>),
    Function {
        ret: Option<TypeId>,
        params: Vec<TypeId>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Type {
    pub name: Option<String>,
    pub size: u32,
    pub kind: TypeKind,
}

/// The debug information of an application.
#[derive(Debug, Clone)]
pub struct DebugInfo {
    /// Paths of the source files (index = file number in the lines).
    pub files: Vec<String>,
    rows: Vec<LineRow>,
    pub functions: Vec<Function>,
    pub globals: Vec<Variable>,
    types: Vec<Type>,
    /// The "pointer to T" type for each known type (`None`: `void *`).
    pointers: std::collections::HashMap<Option<TypeId>, TypeId>,
    /// The addresses of functions and variables by (mangled) symbol name: to call a member function.
    pub(crate) symbol_addresses: std::collections::HashMap<String, u32>,
    /// The program is in C++ or Rust: type names are written without `struct`.
    pub(crate) qualified_names: bool,
    /// The `.debug_frame` section, to unwind the stack.
    frame: Option<Arc<[u8]>>,
}

impl DebugInfo {
    /// Reads the `.debug_*` sections (name, content). Returns `None` when they contain no function.
    pub fn from_sections(sections: &[(&str, &[u8])]) -> Result<Option<Self>, String> {
        parse::parse(sections)
    }

    pub fn ty(&self, id: TypeId) -> &Type {
        &self.types[id]
    }

    pub fn type_count(&self) -> usize {
        self.types.len()
    }

    /// The name of a type, as in C (`int`, `Point`, `char *`, `uint8_t [3]`).
    pub fn type_name(&self, id: Option<TypeId>) -> String {
        let Some(id) = id else {
            return "void".to_owned();
        };
        self.type_name_depth(id, 0)
    }

    fn type_name_depth(&self, id: TypeId, depth: u32) -> String {
        let t = &self.types[id];
        if depth > 12 {
            return "…".to_owned();
        }
        let inner = |this: &Self, target: Option<TypeId>| match target {
            Some(t) => this.type_name_depth(t, depth + 1),
            None => "void".to_owned(),
        };
        match &t.kind {
            TypeKind::Pointer(target) => {
                let name = inner(self, *target);
                if name.ends_with('*') {
                    format!("{name}*")
                } else {
                    format!("{name} *")
                }
            }
            TypeKind::Reference(target) => format!("{} &", inner(self, *target)),
            TypeKind::Const(Some(target))
                if matches!(self.types[*target].kind, TypeKind::Pointer(_)) =>
            {
                format!("{} const", self.type_name_depth(*target, depth + 1))
            }
            TypeKind::Const(target) => format!("const {}", inner(self, *target)),
            TypeKind::Volatile(target) => format!("volatile {}", inner(self, *target)),
            TypeKind::Array { elem, counts } => {
                // The dimensions of an array of arrays are written one after the other: `int [3][4]`.
                let mut dims: String = counts
                    .iter()
                    .map(|c| c.map_or("[]".to_owned(), |n| format!("[{n}]")))
                    .collect();
                let mut inner = *elem;
                while let TypeKind::Array { elem: next, counts } = &self.types[inner].kind {
                    dims += &counts
                        .iter()
                        .map(|c| c.map_or("[]".to_owned(), |n| format!("[{n}]")))
                        .collect::<String>();
                    inner = *next;
                }
                format!("{} {dims}", self.type_name_depth(inner, depth + 1))
            }
            TypeKind::Function { ret, params } => {
                let list: Vec<String> = params
                    .iter()
                    .map(|p| self.type_name_depth(*p, depth + 1))
                    .collect();
                format!("{} ({})", inner(self, *ret), list.join(", "))
            }
            // C++ and Rust write the name alone (`shapes::Rect`); C writes `struct Item`.
            TypeKind::Struct { union, .. } => match (&t.name, self.qualified_names) {
                (Some(name), true) => name.clone(),
                (name, _) => format!(
                    "{} {}",
                    if *union { "union" } else { "struct" },
                    name.as_deref().unwrap_or("{…}")
                ),
            },
            TypeKind::Enum { .. } if self.qualified_names && t.name.is_some() => {
                t.name.clone().unwrap_or_default()
            }
            TypeKind::Enum { .. } => format!("enum {}", t.name.as_deref().unwrap_or("{…}")),
            _ => t.name.clone().unwrap_or_else(|| "?".to_owned()),
        }
    }

    /// Removes `typedef`, `const` and `volatile` to reach the type that describes the representation.
    pub fn strip(&self, mut id: TypeId) -> TypeId {
        for _ in 0..32 {
            match &self.types[id].kind {
                TypeKind::Typedef(Some(t))
                | TypeKind::Const(Some(t))
                | TypeKind::Volatile(Some(t)) => id = *t,
                _ => break,
            }
        }
        id
    }

    /// The size of a type, in bytes (arrays and `typedef`s are resolved).
    pub fn size_of(&self, id: TypeId) -> u32 {
        let s = self.strip(id);
        let t = &self.types[s];
        match &t.kind {
            TypeKind::Array { elem, counts } => {
                let n: u32 = counts.iter().map(|c| c.unwrap_or(0)).product();
                n * self.size_of(*elem)
            }
            TypeKind::Pointer(_) => 4,
            _ => t.size,
        }
    }

    // ---- lines --------------------------------------------------------------------------------------------------

    pub fn rows(&self) -> &[LineRow] {
        &self.rows
    }

    /// The source line that contains `address`.
    pub fn line_at(&self, address: u32) -> Option<&LineRow> {
        let index = self.rows.partition_point(|r| r.address <= address);
        let row = self.rows.get(index.checked_sub(1)?)?;
        // The last row of a sequence has no successor: `end_sequence` closes the range.
        (!row.end_sequence).then_some(row)
    }

    /// The addresses where to set a breakpoint for `file:line`: those of the first line that has code from `line` on
    /// (like GDB), one address per contiguous block of code (a `for` loop line often has two).
    pub fn addresses_for_line(&self, file: u32, line: u32) -> (u32, Vec<u32>) {
        let mut best: Option<u32> = None;
        for r in self
            .rows
            .iter()
            .filter(|r| r.file == file && r.is_stmt && !r.end_sequence)
        {
            if r.line >= line && best.is_none_or(|b| r.line < b) {
                best = Some(r.line);
            }
        }
        let Some(found) = best else {
            return (line, Vec::new());
        };
        let mut out: Vec<u32> = Vec::new();
        let mut previous_matched = false;
        for r in &self.rows {
            let matches = r.file == file && r.line == found && r.is_stmt && !r.end_sequence;
            if matches && !previous_matched {
                out.push(r.address);
            }
            previous_matched = matches;
        }
        (found, out)
    }

    /// The address where to set a breakpoint "at the start of the function": after the prologue (the second line of the function).
    pub fn after_prologue(&self, f: &Function) -> u32 {
        let mut seen_first = false;
        for r in self
            .rows
            .iter()
            .filter(|r| r.address >= f.low && r.address < f.high && r.is_stmt)
        {
            if !seen_first {
                seen_first = true;
            } else if r.address > f.low {
                return r.address;
            }
        }
        f.low
    }

    /// The file number of a path given in full or by its name (`main.c`, `src/main.c`).
    pub fn find_file(&self, name: &str) -> Option<u32> {
        let wanted = name.replace('\\', "/");
        let mut best: Option<(usize, u32)> = None;
        for (i, f) in self.files.iter().enumerate() {
            let f = f.replace('\\', "/");
            if f == wanted
                || f.ends_with(&format!("/{wanted}"))
                || wanted.ends_with(&format!("/{f}"))
            {
                let score = if f == wanted {
                    usize::MAX
                } else {
                    wanted.len()
                };
                if best.is_none_or(|(s, _)| score > s) {
                    best = Some((score, i as u32));
                }
            }
        }
        best.map(|(_, i)| i)
    }

    // ---- functions and variables ----------------------------------------------------------------------------------

    /// The function whose code contains `pc`.
    pub fn function_at(&self, pc: u32) -> Option<&Function> {
        self.functions.iter().find(|f| f.low <= pc && pc < f.high)
    }

    pub fn function_named(&self, name: &str) -> Option<&Function> {
        // The exact name first (`main`), then the full name or its end (`Chunk::generate`).
        self.functions
            .iter()
            .find(|f| f.name == name || f.qualified.as_deref() == Some(name))
            .or_else(|| self.functions.iter().find(|f| f.is_named(name)))
    }

    /// Among functions with the same name (overloads), the one that best fits these arguments: same number of parameters, then
    /// same kinds (float or integer).
    pub fn best_overload<'a>(
        &'a self,
        candidates: &[&'a Function],
        args: &[bool],
    ) -> Option<&'a Function> {
        let is_float = |ty: Option<TypeId>| {
            ty.is_some_and(|t| {
                matches!(self.ty(self.strip(t)).kind, TypeKind::Base(Encoding::Float))
            })
        };
        candidates.iter().copied().max_by_key(|f| {
            // `this` (artificial) is not in `args` when calling a free function; the last parameters are compared.
            let params: Vec<bool> = f.params.iter().map(|p| is_float(p.ty)).collect();
            let offset = params.len().saturating_sub(args.len());
            let same_count = params.len() == args.len() || params.len() == args.len() + 1;
            let matching = args
                .iter()
                .zip(&params[offset..])
                .filter(|(a, p)| a == p)
                .count();
            (same_count, matching, std::cmp::Reverse(f.low))
        })
    }

    /// The function whose code starts at `address`.
    pub fn function_at_start(&self, address: u32) -> Option<&Function> {
        self.functions.iter().find(|f| f.low == address & !1)
    }

    /// All the functions with this name (C++ overloads): preferably those whose name is exactly the requested one.
    pub fn functions_named(&self, name: &str) -> Vec<&Function> {
        let exact: Vec<&Function> = self
            .functions
            .iter()
            .filter(|f| f.name == name || f.qualified.as_deref() == Some(name))
            .collect();
        if !exact.is_empty() {
            return exact;
        }
        self.functions.iter().filter(|f| f.is_named(name)).collect()
    }

    /// The member function `name` of class `ty` (or of one of its bases), with the offset of the base where it is found.
    pub fn find_method(&self, ty: TypeId, name: &str, args: usize) -> Option<(&Method, u32)> {
        let TypeKind::Struct {
            fields, methods, ..
        } = &self.ty(self.strip(ty)).kind
        else {
            return None;
        };
        let by_name = || methods.iter().filter(|m| m.name == name);
        if let Some(m) = by_name()
            .find(|m| m.params == args)
            .or_else(|| by_name().next())
        {
            return Some((m, 0));
        }
        fields.iter().filter(|f| f.base).find_map(|f| {
            self.find_method(f.ty, name, args)
                .map(|(m, o)| (m, o + f.offset))
        })
    }

    /// The function that implements the method `name` of the type named `type_name`, when the type does not list it (the methods of a
    /// Rust `impl`, of a class outside its declaration): from the full name of the function.
    pub fn method_function(&self, type_name: &str, name: &str, args: usize) -> Option<&Function> {
        let plain = format!("{type_name}::{name}");
        let nested = format!("::{plain}");
        let as_trait = format!("<{type_name} as ");
        let suffix = format!(">::{name}");
        let candidates: Vec<&Function> = self
            .functions
            .iter()
            .filter(|f| {
                f.qualified.as_deref().is_some_and(|q| {
                    q == plain
                        || q.ends_with(&nested)
                        || (q.starts_with(&as_trait) && q.ends_with(&suffix))
                })
            })
            .collect();
        candidates
            .iter()
            .copied()
            .find(|f| f.params.len() == args + 1 || f.params.len() == args)
            .or_else(|| candidates.first().copied())
    }

    /// The address of the member function `method` (through its virtual table if it is virtual) of the object at `object`.
    pub fn method_address(&self, method: &Method) -> Option<u32> {
        method
            .linkage
            .as_ref()
            .and_then(|l| self.symbol_addresses.get(l))
            .map(|a| a & !1)
    }

    /// Gives their full name to C++ and Rust functions, from the application's symbols (address, mangled name).
    pub fn attach_symbols<'a>(&mut self, symbols: impl IntoIterator<Item = (u32, &'a str)>) {
        let symbols: Vec<(u32, &'a str)> = symbols.into_iter().collect();
        self.symbol_addresses = symbols.iter().map(|(a, n)| ((*n).to_owned(), *a)).collect();
        let by_address: std::collections::HashMap<u32, &str> =
            symbols.iter().map(|(a, n)| (a & !1, *n)).collect();
        // A global variable: its full name comes from the symbol at its address (`DW_OP_addr`).
        for v in &mut self.globals {
            if let Location::Expr(e) = &v.location
                && e.len() == 5
                && e[0] == 0x03
            {
                let address = u32::from_le_bytes([e[1], e[2], e[3], e[4]]);
                if let Some(name) = by_address.get(&address) {
                    let q = crate::symbols::qualified(name);
                    if q != *name && q != v.name {
                        v.qualified = Some(q);
                    }
                }
            }
        }
        for f in &mut self.functions {
            if let Some(name) = by_address.get(&f.low) {
                let q = crate::symbols::qualified(name);
                if q != *name && q != f.name {
                    f.qualified = Some(q);
                }
            }
        }
    }

    /// The local variables visible at `pc`, from the closest (most nested block) to the farthest; the
    /// parameters come last.
    pub fn visible_locals(&self, pc: u32) -> Vec<&Variable> {
        let Some(f) = self.function_at(pc) else {
            return Vec::new();
        };
        let mut chain: Vec<&Scope> = vec![&f.body];
        let mut current = &f.body;
        while let Some(child) = current.children.iter().find(|c| c.contains(pc)) {
            chain.push(child);
            current = child;
        }
        let mut out: Vec<&Variable> = Vec::new();
        for scope in chain.iter().rev() {
            out.extend(scope.vars.iter());
        }
        out.extend(f.params.iter());
        out
    }

    /// A variable by its name, at `pc`: local, parameter, then global.
    pub fn find_variable(&self, pc: u32, name: &str) -> Option<&Variable> {
        let named = |v: &&Variable| v.name == name || v.qualified.as_deref() == Some(name);
        self.visible_locals(pc)
            .into_iter()
            .find(|v| v.name == name)
            .or_else(|| self.globals.iter().find(named))
            // The end of a full name (`counter`, `Shape::counter`).
            .or_else(|| {
                self.globals.iter().find(|v| {
                    v.qualified
                        .as_deref()
                        .is_some_and(|q| q.ends_with(&format!("::{name}")))
                })
            })
    }

    // ---- the stack ------------------------------------------------------------------------------------------------

    /// The `.debug_frame` section (empty if the application has none).
    pub(crate) fn frame_section(&self) -> Option<&Arc<[u8]>> {
        self.frame.as_ref()
    }
}
