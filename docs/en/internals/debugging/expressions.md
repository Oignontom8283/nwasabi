---
title: "Expressions"
description: "The Nwasabi C expression language: lexicon, grammar, typed operands, conversions, assignments, function calls on the emulator with the AAPCS ABI, and effects on the history."
---

# Expressions

::: tip In short
Expressions are a **mini-C** evaluated in the context of the stopped program. Reading is safe; writing or calling a function **modifies the device**, and restarts the history from zero.
:::


`debuginfo/expr.rs` (about 1,400 lines) evaluates the expressions you type to look at or change a variable: `x`, `shape.corner.x`, `*p`, `&n`, `a[2][3]`, `n + 1`, `(char)n`, `sizeof(Shape)`, `x = 5`, `i++`, `n > 2 ? a : b`, `factorial(4)`, `$r0 = 1`.
**The syntax is that of C**, whatever the language of the application (see [C++ and Rust](./languages.md) for what is added there).

## Lexicon

The lexer recognizes: identifiers (`::` included: `shapes::Rect`, `Stack<int, 4>::push`), registers (`$r0`…`$r15`, `$sp`, `$lr`, `$pc`), integers (decimal, `0x`, suffixes `u`, `l`), floats (`1.5`, `1e-3`, suffix `f`), characters (`'A'`, `'\n'`, `'\x41'`, `'\0'`),
and punctuation (`<<=`, `>>=`, `&&`, `||`, `==`, `!=`, `<=`, `>=`, `++`, `--`, `->`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<`, `>>`, `::`…).

## Grammar

A recursive descent parser, by C precedence levels:

The levels, from lowest precedence (top) to highest (bottom):

| Level | Operators | Associativity |
|---|---|---|
| comma | `,` | left |
| assignment | `=` `+=` `-=` `*=` `/=` `%=` `&=` `\|=` `^=` `<<=` `>>=` | right |
| conditional | `? :` | right |
| logical or | `\|\|` | left |
| logical and | `&&` | left |
| bitwise or, xor, and | `\|` then `^` then `&` | left |
| equality | `==` `!=` | left |
| comparison | `<` `<=` `>` `>=` | left |
| shifts | `<<` `>>` | left |
| addition | `+` `-` | left |
| product | `*` `/` `%` | left |
| unary | `-` `+` `!` `~` `*` `&` `++` `--` `sizeof` `(type)` | right |
| suffix | `[ ]` `( )` `.` `->` `++` `--` | left |
| primary | number, character, register, `( expression )`, name (variable, function, enumeration constant, type) | |

`try_type` decides whether `(…)` is a cast: it tries to read a **type name** (`unsigned char`, `struct Item`, `Point *`, `uint8_t`, `shapes::Rect *`). Names are compared ignoring spaces and with a **search from the end** (`Rect` finds
`shapes::Rect`), excluding declarations with no content.

## Operands: `Operand`

Each sub-expression produces an `Operand`:

| `Operand` | Meaning |
|---|---|
| `Int` | 64-bit integer (sign carried separately) |
| `Float` | `f64` |
| `Typed` | a value read according to a type, with its place (modifiable) |
| `Object` | a structure, a union, an array: a place and a type |
| `Address` | an address with a pointed-to type |
| `Func` | a function (address, prototype) |
| `Overloads` | several functions with the same name (C++) |
| `Register` | a register of the frame |
| `Void` | nothing (call with no return value) |

Arithmetic follows C: promotion of small integers, signed 64-bit integer, unsigned if one operand is; division by zero → error; `%`; bounded shifts; comparisons return 0 or 1; **pointer** arithmetic multiplies by the size of the pointed-to object
and `p - q` divides; float as soon as one operand is. `cast` converts to an integer of the wanted size (`truncate`), to a float, to a pointer; `(unsigned char)-1` gives 255.

## Writing: `store`

An assignment (`=` and the compound ones) and `++`/`--` write through `Target::write` at the address of the place, truncated to the size of the type, or through `set_register` for a register. Writing to **flash is refused** (`0x9000_0000..0xA000_0000`): only the simulated
kernel programs flash. A written `$pc` loses its bit 0; `$sp` its two low bits.

## Calling a function: `Target::call`

`fib(6)`, `rect.area()`, `op(3, 4)` (function pointer). The debugger runs **the function on the emulator**, as a real debugger would on a board:

```mermaid
flowchart TD
  A(["Target::call(function, arguments)"]) --> B["Save: processor,<br/>kernel, restore point"]
  B --> C["Place the arguments (AAPCS, hardware floating point)<br/>integers: r0–r3 then stack<br/>float: s0–s15 · double: aligned pairs d0–d7"]
  C --> D["sp = (sp − 256) aligned to 8<br/>lr = application entry | 1<br/>pc = function"]
  D --> E["Set a temporary breakpoint<br/>on the application entry<br/>(the address where the function 'returns')"]
  E --> F["Run in slices of 200,000 instructions"]
  F --> G{"Result of run"}
  G -- "Breakpoint on the entry" --> H["Read r0, r1, s0, s1<br/>(CallResult)"]
  G -- "Budget, Frame, other breakpoint" --> I{"More than 50,000,000<br/>instructions?"}
  I -- no --> F
  I -- yes --> X(["Error: the call does not finish"])
  G -- Sleep --> J["let virtual time pass"] --> F
  G -- "Fault or other stop" --> Y(["Error: fault or unexpected stop"])
  H --> K["Restore processor, kernel, restore point<br/>Memory KEEPS the effects of the call"]
  X --> K
  Y --> K
  K --> L(["dirty = true → the history will restart from zero"])

  classDef arret fill:#fde2e2,stroke:#d9534f,color:#5a0000
  class X,Y arret
```

The type of the result comes from the prototype: integer according to its size (64 bits: `r0:r1`), float (`s0`) or double (`s0:s1`), pointer. Functions that **return a structure or an array** are run but their result is refused; **structure
arguments** are not handled.

A call made **on the application paused at any point** requires the stack to be sound: the call writes below `sp`.

## C++: methods, `this`, overloads

`call_method` looks for the method (`find_method`, `method_function`) in the type (and its bases), then its address (`method_address`): by the qualified function name, or, for a **virtual** method, through the **virtual function table**: the `_vptr` pointer
of the place and the slot number given by `DW_AT_vtable_elem_location`. `this` is passed in `r0`. **Overloads** (`Overloads`) are resolved by `best_overload` according to the number and kind of arguments (integers, floats, pointers); floating-point
arguments follow the ABI above. In a member function, an unknown name is looked up as a member of `*this` (**implicit `this`**).

## Effects on the history

Each source command that evaluates (`eval`, `assign`) reports whether it modified the device (`with_context` returns `(value, dirty)`); **`history_reset`** then applies. Pure reads do not touch the history ([History](./history.md)).

## In the code

| Where | What |
|---|---|
| [`expr.rs`](code:src/debuginfo/expr.rs) | the lexer, the parser and the evaluator |
| [`evaluate`](code:src/debuginfo/expr.rs#evaluate) | the entry point |
| [`lex`](code:src/debuginfo/expr.rs#lex), [`Token`](code:src/debuginfo/expr.rs#Token) | the tokens |
| [`Operand`](code:src/debuginfo/expr.rs#Operand), [`Parser`](code:src/debuginfo/expr.rs#Parser) | the intermediate values and the parser |
| [`binary_precedence`](code:src/debuginfo/expr.rs#binary_precedence) | the precedence table |
| [`truncate`](code:src/debuginfo/expr.rs#truncate) | conversion to an integer of a given size |
| [`Target`](code:src/debuginfo/eval.rs#Target), [`CallArg`](code:src/debuginfo/eval.rs#CallArg), [`CallResult`](code:src/debuginfo/eval.rs#CallResult) | what the evaluator asks of the device |
| [`EmuTarget`](code:src/session/source.rs#EmuTarget) | the implementation on the emulator: read, write, registers, **call** |
| [`CALL_BUDGET`](code:src/session/source.rs#CALL_BUDGET) | the limit of a call |
| [`with_context`](code:src/session/source.rs#with_context) | builds the context of a frame, also returns `dirty` |
| [`types.rs`](code:src/debuginfo/types.rs) | `complete`: base types, pointers, nested arrays |

## Why an evaluator of our own

GDB can evaluate expressions, but **not** in the web page nor without GDB. A built-in evaluator gives the same syntax to the console, to the watches and to the "watched expressions" area, and it can talk **directly** to the emulator: call a function with no protocol, restore the exact state of the processor afterwards, know whether the device was modified (`dirty`). It evaluates in C whatever the language: a common syntax is easier to remember than one dialect per language.

The **`Target` trait** is the trick: the evaluator knows neither `Emulator` nor `Memory`, only "read here, write there, call that". It is tested with a fake in-memory target.

## To modify

- **A new operator**: [`binary_precedence`](code:src/debuginfo/expr.rs#binary_precedence) (or the unary level), the lexer if it is not already a symbol, then the computation in [`Parser`](code:src/debuginfo/expr.rs#Parser). Add a test in [`debugger.rs`](code:tests/debugger.rs).
- **A new kind of operand**: a variant of [`Operand`](code:src/debuginfo/expr.rs#Operand), handled in **all** the functions that consume it (`finish`, `cast`, `store`…); the compiler flags incomplete `match`es.
- **Make a call fail sooner, or later**: [`CALL_BUDGET`](code:src/session/source.rs#CALL_BUDGET).
- **An expression that modifies the device without saying so**: a serious bug (the history would be wrong). Every path that writes goes through [`Target::write`](code:src/debuginfo/eval.rs#Target) or `set_register`, which set `dirty`.
