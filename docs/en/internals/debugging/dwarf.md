---
title: "DWARF debug information"
description: "Reading the DWARF sections with gimli, simple DebugInfo structures, line tables, functions, variables, location lists, types, and evaluation of location expressions."
---

# DWARF debug information

::: tip In short
DWARF is the **map** the compiler attaches to the program: which source line matches which address, where each variable lives, what its type is. Nwasabi reads it once and builds simple structures from it.
:::


`debuginfo/` reads the `.debug_*` sections **once**, on first use (`Emulator::debug_info`, cached: `Some(None)` if the application has none), into **simple structures** (`DebugInfo`): queries
(address → line, line → addresses, variables visible at an address, call stack) no longer need `gimli`.

The sections come from `LinkedApp::debug`, with relocations already applied ([App and ELF export](../linking/application.md#debug-information)). Reading uses `gimli` 0.34 with the features
`read`, `std` and `endian-reader`. DWARF versions 2 to 5; tested with the DWARF 5 of GCC 14.2 (C and C++) and the DWARF 4 of `rustc` 1.96.

## `DebugInfo` structures

| Field | Content |
|---|---|
| `files` | paths of the source files (index = file number used by the lines) |
| `rows: Vec<LineRow>` | the **line table**: `address`, `file`, `line`, `column`, `is_stmt` (start of a source statement: where a line breakpoint is placed), `end_sequence` |
| `functions: Vec<Function>` | `name`, `low`, `high`, `file`, `line`, `params`, `body: Scope`, `frame_base`, `ret`, `external`, `qualified` |
| `globals: Vec<Variable>` | global variables (with `qualified` in C++ and Rust) |
| `types: Vec<Type>` | `Type { name, size, kind }`, indexed by `TypeId` |
| `symbol_addresses` | addresses by **mangled symbol name**: used to call a member function (see [C++ and Rust](./languages.md)) |
| `qualified_names` | true for a C++ or Rust program: type names are written without `struct` |
| `frame` | the `.debug_frame` section, to unwind the stack |

`Scope { ranges, vars, children }` represents a **`{ … }` block**: its variables are visible only within its addresses. `visible_locals(pc)` walks the blocks that contain `pc`.

### Variables and locations

`Variable { name, ty, location, file, line, is_param, qualified, const_value }`. `Location`: `None`, `Expr(bytes)` (a DWARF expression) or `List(Vec<(start, end, expression)>)`, the **location list** of an
optimized variable that changes register or stack slot depending on the address (`Location::at(pc)`). A variable with no location but with `DW_AT_const_value` (`const_value`) is shown with that value.

### Types

`TypeKind`: `Unknown`, `Void`, `Base(Encoding)`, `Pointer`, `Reference` (C++, Rust: always followed), `Struct { fields, union, methods, variants }`, `Array { elem, counts }` (a list of bounds for arrays
with several dimensions), `Enum { variants, under }`, `Typedef`, `Const`, `Volatile`, `Function { ret, params }`. `strip` removes `typedef`, `const` and `volatile`; `type_name` produces the text of the type (`struct Item *`, `Stack<int, 4>`); `size_of` returns the size.

After reading, `types.rs::complete` adds the types that the program did not declare but that expressions need: the common base types (`char`, `short`, `int`, `unsigned…`, `float`, `double`…), pointers of one or
two levels, and multi-dimensional arrays **unfolded into nested arrays** (so that `a[i][j]` is indexed one level at a time).

## From the DWARF file to the structures: `parse.rs`

Reading happens in **several passes** over the entries (`DW_TAG_*`):

1. **`prefix_pass`**: computes, for each entry, its **namespace prefix** (`shapes::`, `main::Counter::`) by walking `DW_TAG_namespace`, `DW_TAG_structure_type`, `DW_TAG_class_type`. It must come before type creation: without it, a type
   (`Shape` in Rust) would be created before its prefix is known and would stay unqualified.
2. **Main pass**: creates the types (`Type`), functions, parameters, variables, blocks. The relative depths from `gimli` are used to attach each entry to its parent (`OpenKind`: `Function`, `Block`, `Namespace`, `Skip`);
   a namespace is not a `Skip` (the globals of a Rust namespace would be lost).
3. **Attachment**: member functions receive their qualified name from their symbol (`attach_symbols`), and so do globals (see [C++ and Rust](./languages.md)).

Lines are read with the line program (`.debug_line`), keeping `is_stmt` and the ends of sequences.

## Evaluating locations: `eval.rs`

`locate(expr, ctx) -> Place` evaluates a DWARF **location expression** with a value stack. `Context` holds the registers `r0`–`r15` of the frame, the floating-point registers, the CFA, the frame base (`DW_AT_frame_base`) and a
reference to memory (`dyn Target`). Supported operations: `DW_OP_addr`, constants (`DW_OP_const*`, `DW_OP_lit0`–`31`, `DW_OP_constu/s`), stack manipulation (`dup`, `drop`, `over`, `pick`, `swap`, `rot`), `DW_OP_deref` and `DW_OP_deref_size`, 32-bit arithmetic and logic
(`and`, `minus`, `mod`, `mul`, `or`, `plus`, `shl`, `shr`, `shra`, `xor`, signed `div`), comparisons (`eq`, `ge`, `gt`, `le`, `lt`, `ne`), `DW_OP_plus_uconst`, `DW_OP_reg0`–`31` and `regx`, `DW_OP_breg0`–`31` and `bregx`,
`DW_OP_fbreg`, `DW_OP_call_frame_cfa`, `DW_OP_piece`, `DW_OP_stack_value`. `DW_OP_entry_value` (the value of a parameter at function entry) is unknown here: `OptimizedOut`. The result, a `Place`, is: an address in memory, a register, a computed value (least significant bytes first), a **split value** (`Pieces`, several
pieces with their size) or `OptimizedOut`.

`read_value(info, type, place, ctx)` reads the value according to the **type** and returns a tree of `Value`: signed or unsigned integer (with the bit field), float, character, boolean, pointer (with the string if it is a `char *`), enumeration (by its name), structure and union
(fields, C++ base as a `<Base>` field), array (nested `counts`), reference (followed), Rust variant. `summary()` gives the one-line text, `to_json()` the unfolded tree that the page displays.

## What the reader does not handle

**Compressed** DWARF (`SHF_COMPRESSED`, `.zdebug`); **split** DWARF (`.dwo`, `.dwp`, external debug files); `.eh_frame` and the ARM exception tables as a stack source (see [Call stack](./stack.md)); the types of the C++ standard
library (no standard library is linked). Code compiled with `-O2` produces `<optimized out>` variables, "inlined" functions with no frame of their own and lines that jump around: these are limits of the compiled code, not of the reader.

## In the code

| File | Role | Where to look |
|---|---|---|
| [`debuginfo/mod.rs`](code:src/debuginfo/mod.rs) | the structures and the queries | [`DebugInfo`](code:src/debuginfo/mod.rs#DebugInfo), [`LineRow`](code:src/debuginfo/mod.rs#LineRow), [`Function`](code:src/debuginfo/mod.rs#Function), [`Variable`](code:src/debuginfo/mod.rs#Variable), [`Scope`](code:src/debuginfo/mod.rs#Scope), [`Location`](code:src/debuginfo/mod.rs#Location), [`TypeKind`](code:src/debuginfo/mod.rs#TypeKind), [`line_at`](code:src/debuginfo/mod.rs#line_at), [`addresses_for_line`](code:src/debuginfo/mod.rs#addresses_for_line), [`after_prologue`](code:src/debuginfo/mod.rs#after_prologue), [`visible_locals`](code:src/debuginfo/mod.rs#visible_locals) |
| [`debuginfo/parse.rs`](code:src/debuginfo/parse.rs) | the `gimli` reader | [`parse`](code:src/debuginfo/parse.rs#parse), [`prefix_pass`](code:src/debuginfo/parse.rs#prefix_pass), [`OpenKind`](code:src/debuginfo/parse.rs#OpenKind) |
| [`debuginfo/types.rs`](code:src/debuginfo/types.rs) | types added after reading | [`complete`](code:src/debuginfo/types.rs#complete), [`type_named`](code:src/debuginfo/types.rs#type_named) |
| [`debuginfo/eval.rs`](code:src/debuginfo/eval.rs) | locations and values | [`locate`](code:src/debuginfo/eval.rs#locate), [`Place`](code:src/debuginfo/eval.rs#Place), [`read_value`](code:src/debuginfo/eval.rs#read_value), [`Value`](code:src/debuginfo/eval.rs#Value), [`Context`](code:src/debuginfo/eval.rs#Context) |
| [`debuginfo/unwind.rs`](code:src/debuginfo/unwind.rs) | stack by CFI | [`unwind`](code:src/debuginfo/unwind.rs#unwind) |
| [`emulator/`](code:src/emulator/mod.rs#debug_info) | reading on demand | [`debug_info`](code:src/emulator/mod.rs#debug_info) |

## Why "simple structures" rather than keeping `gimli`

`gimli` gives lazy access, which is powerful and hard to handle: iterators, offsets, lifetimes. Every query from the page ("which variables at this address?") would have to walk it again. We **read once** into `Vec`s and `HashMap`s, and every query becomes a lookup in arrays. The cost (memory, a single pass) is negligible at the scale of a NumWorks application.

## To modify

- **Read a new kind of DWARF entry**: a branch in the main pass of [`parse.rs`](code:src/debuginfo/parse.rs); if it contains names, take the namespace prefix into account ([`prefix_pass`](code:src/debuginfo/parse.rs#prefix_pass)).
- **A new DWARF location operation**: [`locate`](code:src/debuginfo/eval.rs#locate) (an opcode number, a test in `eval.rs`).
- **A new form of value**: [`TypeKind`](code:src/debuginfo/mod.rs#TypeKind) → [`read_value`](code:src/debuginfo/eval.rs#read_value) → [`summary`](code:src/debuginfo/eval.rs#summary) (text) and [`to_json`](code:src/debuginfo/eval.rs#to_json) (page). The three must evolve together.
- **Tests**: [`debugger.rs`](code:tests/debugger.rs) on [`debugme.c`](code:tests/apps/src/debugme.c), [`debugger_corpus.rs`](code:tests/debugger_corpus.rs) on the corpus.
