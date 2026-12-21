---
title: "C++ and Rust"
description: "How the Nwasabi debugger understands the DWARF information of C++ and Rust: qualified names, classes and bases, virtual methods, references, enumerations with data, demangling."
---

# C++ and Rust

::: tip In short
C++ and Rust add notions that C does not have: qualified names, classes, methods, enumerations with data. Nwasabi finds them again in the DWARF and in the **mangled names** of the symbols.
:::


The DWARF of C++ and Rust describes notions that C does not have. `debuginfo/parse.rs`, `types.rs`, `expr.rs` and `symbols.rs` support them. This page says how; what works or not in practice is in the
[debugging guide](../../guide/debug-c-cpp-rust.md).

## Qualified names

The namespace prefix (`prefix_pass`, [DWARF](./dwarf.md)) gives the **types** their full name (`shapes::Rect`, `Stack<int, 4>`, `main::Counter`). **Functions** and **global variables** get their qualified name from their **symbol**:
`DebugInfo::attach_symbols`, called by `Emulator::debug_info` with the symbols of `LinkedApp::symbols`, matches each function (or variable) address with its mangled symbol, which `symbols::qualified` reduces to the name written in the code **without its
parameters or its hash** (`numcraft::world::Chunk::generate`, `shapes::Shape::counter`). Static members, which have no address in their class, are found this way.

Name resolution (`find_variable`, `function_named`, `functions_named`) tries, in order: the exact name, the qualified name, then the **suffix** at a `::` boundary (`Rect::grow` finds `shapes::Rect::grow`).

## Readable names: demangling

`symbols.rs` uses two crates: `cpp_demangle` (Itanium ABI: `_ZNK4EADK8Keyboard5State7keyDownENS0_3KeyE` → `EADK::Keyboard::State::keyDown(EADK::Keyboard::Key) const`) and `rustc-demangle` (old format `_ZN…17h<hash>E` and v0 format `_RNvC…`).
`demangle(name)` returns the readable name or `name` itself if it is not mangled; the final hash of Rust names (`::h3f2a…`) is removed (`{:#}`). The symbols of the stack, of the disassembly, of `info symbol`, of `break` and of the profile go through it. The web console also looks up
`break` by demangled name (`gdbConsole.ts`).

## C++ classes

`TypeKind::Struct` carries `fields`, `union`, `methods` and `variants`. A `Field` has a `base` flag: a **base class** (`DW_TAG_inheritance`) is a `<Base>` field whose fields are read directly (`find_field` descends into the bases). A `Method` is a
member function declared in the class, with its linkage name (`DW_AT_linkage_name`), its virtual slot number (`DW_AT_vtable_elem_location`), its `this` and its parameters. **References** (`TypeKind::Reference`) are followed everywhere: their value is that of the
object they designate.

**Inline member functions that are never used are not compiled**: the DWARF declares them, but there is no address: calling one gives "the method does not exist in the program". **Templates** (`Stack<int, 4>`) are ordinary types whose name contains the
arguments; those that the program does not instantiate do not exist.

## Method calls

See [Expressions](./expressions.md#c-methods-this-overloads): name resolution, address by symbol (`symbol_addresses`), **virtual call through the virtual function table**, `this` in `r0`, overloads by kind of arguments.

## Rust

- **Enumerations with data**: `DW_TAG_variant_part` gives a `VariantPart { discriminant, variants }`; each `Variant` has a value and fields. The value read is the active variant (`ValueKind::Variant`, `Circle {center = {x = 1, y = 2}, radius = 2}`).
- **`impl` and trait methods**: these are functions whose qualified name contains the type (`main::Counter::advance`, `<main::Shape as main::Area>::area`); `Type::method` is called on an object (`counter.advance()`), the first parameter `self` being the object or
  a reference to it.
- **Statics** in a namespace (`main::GLOBAL_TOTAL`): found through their symbol.
- **Slices** (`&[T]`): a structure with two fields `data_ptr` and `length`.
- **`self` is a reference**: followed, so `self.count` works directly.

## What the runtime kernel does not provide

- **Constructors of global C++ objects**: `_start` does not walk `.init_array`; the global object is therefore **not constructed**. Build your objects in `main`.
- **Exceptions and RTTI**: no unwinding (`.ARM.exidx` is neither placed nor read); compile with `-fno-exceptions -fno-rtti`.
- **Rust**: `core` calls panic functions that the project must provide (or you disable overflow and bounds checks).

## In the code

| Where | What |
|---|---|
| [`symbols.rs`](code:src/symbols.rs) | [`demangle`](code:src/symbols.rs#demangle), [`qualified`](code:src/symbols.rs#qualified) |
| [`prefix_pass`](code:src/debuginfo/parse.rs#prefix_pass) | the namespace prefixes |
| [`struct_members`](code:src/debuginfo/parse.rs#struct_members), [`variant_part`](code:src/debuginfo/parse.rs#variant_part) | members, bases, methods, Rust variants |
| [`attach_symbols`](code:src/debuginfo/mod.rs#attach_symbols) | qualified names from the symbols |
| [`find_variable`](code:src/debuginfo/mod.rs#find_variable), [`functions_named`](code:src/debuginfo/mod.rs#functions_named), [`best_overload`](code:src/debuginfo/mod.rs#best_overload) | name resolution |
| [`find_method`](code:src/debuginfo/mod.rs#find_method), [`method_address`](code:src/debuginfo/mod.rs#method_address) | methods |
| [`Method`](code:src/debuginfo/mod.rs#Method), [`VariantPart`](code:src/debuginfo/mod.rs#VariantPart), [`Variant`](code:src/debuginfo/mod.rs#Variant) | the types that carry them |
| [`call_method`](code:src/debuginfo/expr.rs#call_method), [`find_field`](code:src/debuginfo/expr.rs#find_field) | expression side |
| [`gdbConsole.ts`](code:web/src/gdbConsole.ts) | `break` by demangled name in the page console |

## Why go through the symbols for function names

GCC's DWARF gives a member function its **short name** (`grow`) and a link to its declaration, but not always a usable full name. The file's **symbol** (`_ZN6shapes4Rect4growEi`) contains everything: namespaces, class, parameters. Demangling it gives `shapes::Rect::grow(int)`, which, without its parameters, is the name the programmer writes. This works **for Rust too**, whose qualified names come from the same mechanism.

## To modify

- **A new language that produces DWARF** (Zig, Go…): open a compiled example, read what `gimli` returns in [`parse.rs`](code:src/debuginfo/parse.rs) (unknown `DW_TAG_*` are ignored without error), then add what is missing. Extra mangled names go in [`symbols.rs`](code:src/symbols.rs).
- **One more demangling format**: [`demangle`](code:src/symbols.rs#demangle) tries `cpp_demangle` then `rustc_demangle`; add a case and a test with a real symbol.
- **Test**: the unit tests of [`symbols.rs`](code:src/symbols.rs) (demangling of real C++ and Rust symbols) and [`debugger.rs`](code:tests/debugger.rs); for real C++ or Rust, compile a small project as in the [guide](../../guide/debug-c-cpp-rust.md) and debug it with a real GDB (`gdb_real.rs` automates this check for C).
