---
title: "Debugging a C, C++ or Rust project"
description: "Build a NumWorks app with its debug information, integrate it into a project (just, Make, Cargo), debug it with GDB or an IDE, and evaluate expressions in C, C++ and Rust."
---

# Debugging a C, C++ or Rust project

This page is for the app developer: how to build so that the app can be debugged line by line, how to
plug that into your project and your editor, and what changes from one language to another. What the emulator itself can do (breakpoints,
watchpoints, stack, history) is described in [Debugging in the emulator](./debug-in-emulator.md); what is
supported, and what is not, is in [Supported technologies](../reference/technologies.md).

In every case, the principle is the same: the compiler writes **DWARF debug information** into the object file, `nwlink`
keeps it in the `.nwa`, and Nwasabi reads it at load time. It is not in the image flashed to the calculator: it adds
nothing to the size of the installed app. The tools that read this information (GDB, the Source view, the console) do not depend on the
language; those that only read your sources (an editor's code analysis, `rust-analyzer`) do not need Nwasabi.

## Building

### C

```sh
CFLAGS="$(nwlink eadk-cflags-device) -O0 -g -ffreestanding -fdebug-prefix-map=$(pwd)=."
arm-none-eabi-gcc $CFLAGS -c main.c -o main.o
arm-none-eabi-gcc $CFLAGS $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

`-O0` keeps each variable in memory and each line in place; `-g` writes the debug information;
`-fdebug-prefix-map` replaces the build folder in the source paths (the file no longer has the path of your machine).

### C++

The options are those of C, plus what C++ additionally needs when there is no system and no standard library:

```sh
arm-none-eabi-g++ $CFLAGS -fno-exceptions -fno-rtti -fno-threadsafe-statics -c main.cpp -o main.o
arm-none-eabi-g++ $CFLAGS $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

- no **exceptions** and no **RTTI**: there is no stack unwinder for exceptions;
- a class that has a pure virtual function needs `extern "C" void __cxa_pure_virtual() { for (;;) {} }`;
- a virtual destructor needs the operators `operator delete(void *)` and `operator delete(void *, unsigned int)` (empty, if there is no
  heap);
- the **constructors of global objects are not run**: build your objects in `main`.

### Rust

A Rust app is a `no_std` and `no_main` program whose `main` is a C function:

```rust
#![no_std]
#![no_main]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }

#[unsafe(link_section = ".rodata.eadk_app_name")] #[used] #[unsafe(no_mangle)]
pub static eadk_app_name: [u8; 4] = *b"App\0";
#[unsafe(link_section = ".rodata.eadk_api_level")] #[used] #[unsafe(no_mangle)]
pub static eadk_api_level: u32 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 { 0 }
```

You compile to an object file, then link it like a C app:

```sh
rustc --edition 2024 --target thumbv7em-none-eabihf -C panic=abort -C opt-level=0 -C debuginfo=2 \
  -C target-cpu=cortex-m7 -C relocation-model=static --remap-path-prefix "$(pwd)=." --emit=obj -o main.o main.rs
arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

### Rust with Cargo

A Cargo project produces a static library that you link like an object file. `Cargo.toml`:

```toml
[package]
name = "game"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["staticlib"]

[profile.dev]
panic = "abort"
opt-level = 0
debug = 2
overflow-checks = false
debug-assertions = false

[profile.release]
panic = "abort"
debug = 2
```

`.cargo/config.toml` (the target applies to `cargo build`, `cargo check` and `rust-analyzer`):

```toml
[build]
target = "thumbv7em-none-eabihf"
rustflags = ["-C", "target-cpu=cortex-m7", "-C", "relocation-model=static", "--remap-path-prefix=/path/to/project=."]
```

The code is that of `main.rs` above, placed as is in `src/lib.rs`. Linking reuses the command line of
the C app, with the whole library (`--whole-archive`, otherwise the linker only keeps what it thinks is used):

```sh
arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib \
  -Wl,--whole-archive target/thumbv7em-none-eabihf/debug/libgame.a -Wl,--no-whole-archive icon.o -o game.nwa
```

### The `core` library and panics

The `core` library calls panic functions for bounds and overflow checks: if your project does not provide them,
linking fails on `core::panicking::…`. Turn these checks off (`-C overflow-checks=off`, `get_unchecked` instead of indexing) or
provide them.

## Integrating into the project

A recipe (`just`, `make`, a build script) that compiles and links with `-g`, plus the Nwasabi server which reloads the
`.nwa` at each change, gives a short loop: you save, you rebuild, the page updates with the same breakpoints.

```make
# Makefile
game.nwa: main.o icon.o
	arm-none-eabi-gcc $(CFLAGS) $(LDFLAGS) -nostdlib $^ -o $@

debug: game.nwa
	nwasabi --nwa game.nwa --src . --gdb 3333

elf: game.nwa
	nwasabi-cli link game.nwa --elf game.elf
```

```just
# justfile
build:
    cargo build
    arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib \
      -Wl,--whole-archive target/thumbv7em-none-eabihf/debug/libgame.a -Wl,--no-whole-archive icon.o -o game.nwa

debug: build
    nwasabi --nwa game.nwa --src . --gdb 3333
```

Two points to watch:

- the **addresses** of the exported ELF depend on the calculator model and on the page's firmware: generate it with the same `--model` and the
  same `--firmware`, or let the server write it (`--elf-out`, with `--gdb`), always for the device it runs;
- the **paths** of the sources in the debug information are those of the machine that built the app. `--fdebug-prefix-map` (C and C++) and
  `--remap-path-prefix` (Rust) bring them back to the project folder; the server then finds the files by the end of their path.

## Seeing what you debug

```sh
nwasabi --nwa app.nwa --src .
```

Open the **Debugging** tab, then the **Source** view. The text of the files is not in the `.nwa`: `--src` gives the folder where the server
reads them (without it, drag the files into the view). Set a breakpoint by clicking to the left of a line, or in the console: `break main`,
`break file.c:42`.

## GDB

The `nwasabi` server can offer a **GDB server**: a debugger (GDB, or an editor that drives it) connects to it as to a debug
probe, and drives **the emulation the page shows**: what GDB does (steps, breakpoints, memory) shows in the page, and the other way around.

```sh
nwasabi --nwa game.nwa --gdb 3333
```

It is **not enabled by default**, neither on the server side nor on the page side: the page must explicitly accept a debugger (the
"Accept a GDB debugger" checkbox in the GDB view, unchecked at each opening), or the server must be started with `--gdb-accept`. As long as
that is not the case, a connection is refused. With `--gdb`, the server runs the emulation: the debugger connects to it
directly, and the page displays it.

For GDB to know the **functions, lines and variables**, give it the app linked in ELF format: the server writes it
with `--elf-out game.elf`, always for the device it runs (model and firmware included). Without this option: the
"Download the application's ELF" button in the GDB view, or `nwasabi-cli link game.nwa --elf game.elf` with the same `--model` and the same `--firmware`
as the page, because the addresses depend on them:

```
(gdb) file game.elf
(gdb) target remote 127.0.0.1:3333
(gdb) break main
(gdb) list
(gdb) continue
(gdb) x/8xw $sp
(gdb) stepi
(gdb) reverse-stepi
```

What is supported: reading and writing registers and memory, breakpoints, watchpoints (`watch`,
`rwatch`, `awatch`), stepping, resuming, interrupting (Ctrl+C), and **debugging by going back in time** (`reverse-stepi`,
`reverse-continue`, thanks to the history, started at connection).

Good to know:

- only one debugger at a time;
- reloading the app (or changing model) ends the current session: GDB learns that the program has exited, and the next
  session starts again with the new ELF (see [When the app is reloaded](./server.md#when-the-app-is-reloaded));
- the server only listens on this machine (`--host` changes the address): do not open this port to a network you do not
  trust, because a debugger can modify memory and registers;
- for a debugger without an open page, `--gdb-headless 3333` (with `--nwa`) starts a separate emulation, which loads the app
  as it is on disk and starts again from zero at each connection;
- with `--gdb`, the app is already running when the debugger connects: `monitor reset` starts it again from its entry point and
  keeps it paused, so that the breakpoints set afterwards are not missed (GDB keeps its registers in a cache:
  `maintenance flush register-cache` makes it read them again);
- the protocol is GDB's Remote Serial Protocol, with an XML description of the Cortex-M registers, no-acknowledgment mode, `vCont`, software and hardware breakpoints, `ReverseStep` and `ReverseContinue`;
- without `file game.elf`, GDB only knows addresses and disassembly; with it (and an app built with `-g`), `list`,
  `info locals`, `print`, `next`, `finish`, `backtrace` and breakpoints on a line work as on any target.

## Editors and IDEs

What Nwasabi speaks is the GDB protocol (see [GDB](#gdb)). Any editor that can drive GDB on a remote target can therefore
connect to it, without any Nwasabi-specific extension: the server (`--gdb 3333`) plays the role of the debug probe, and the app linked in
ELF format (`--elf-out game.elf`) that of the program to debug. The debugger must be accepted (checkbox of the GDB view, or `--gdb-accept`), or the
server must be started with `--gdb-headless 3333`, which does not need a page.

So that a single key (F5) chains everything, start the server once:

```sh
nwasabi --nwa game.nwa --src . --gdb 3333 --gdb-accept --auto-reload --elf-out game.elf --open
```

Each time debugging starts, the editor rebuilds the app; the server sees the new `.nwa`, reloads it and writes the new ELF;
the task waits for that to be done (`/__nwasabi/elf/wait`), then GDB connects with the right symbols.

### Visual Studio Code

With Microsoft's C/C++ extension, a `.vscode/launch.json` that connects to the server:

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Nwasabi",
      "type": "cppdbg",
      "request": "launch",
      "program": "${workspaceFolder}/game.elf",
      "cwd": "${workspaceFolder}",
      "MIMode": "gdb",
      "miDebuggerPath": "gdb-multiarch",
      "miDebuggerServerAddress": "127.0.0.1:3333",
      "stopAtEntry": false,
      "postRemoteConnectCommands": [
        { "text": "monitor reset" },
        { "text": "maintenance flush register-cache" }
      ],
      "preLaunchTask": "build"
    }
  ]
}
```

`"program"` is the `--elf-out` file. The two `postRemoteConnectCommands` start the app again from its beginning, paused, before the
editor sets its breakpoints and lets it continue. The `build` task of a `.vscode/tasks.json` builds, then waits for the server to have reloaded
the app and written its ELF:

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "build",
      "type": "shell",
      "command": "make game.nwa && curl -sf 'http://127.0.0.1:8080/__nwasabi/elf/wait?timeout=10000'"
    }
  ]
}
```

The *Native Debug* extension (`"type": "gdb"`, `"request": "attach"`, `"target": "127.0.0.1:3333"`, `"remote": true`) and *Cortex-Debug* (an "external" server,
`gdbTarget` set to `127.0.0.1:3333`) are set up the same way. For Rust, these configurations also work: the debugger is GDB, which reads
the DWARF from `rustc`. The `CodeLLDB` option (LLDB) also speaks the remote protocol (`gdb-remote`), but Nwasabi has only been verified with GDB.

### CLion, Eclipse, Zed, Neovim

Same principle: a remote GDB target ("Remote Debug", "GDB Hardware Debugging", `target remote`), the `game.elf` program, the address `127.0.0.1:3333`.
With Neovim, `nvim-dap` calls `gdb --interpreter=dap` (GDB 14 and later).

### rust-analyzer

`rust-analyzer` is a language server: it analyzes the code (completion, errors, types) without running or debugging anything, and does not need
Nwasabi. It reads the project's `Cargo.toml` and `.cargo/config.toml`: with the `thumbv7em-none-eabihf` target set as above, it analyzes the
code for the right architecture, with `core` and no `std`. A `no_std` project has no tests to run: turn off the editor's "Run" and
"Debug" lenses (`"rust-analyzer.lens.run.enable": false`) and start debugging with the configuration above. So that it
does not look for tests in a `no_std` library, set `test = false` in the `[lib]` section.

Same separation for `clangd` in C and C++: it reads a `compile_commands.json` (for example produced by `bear -- make`) and does not need the debugger.

## Expressions

The console (`print`), the "Watched expressions" area of the Source view and the protocol's `eval` command evaluate expressions with
C syntax, whatever the program's language:

| What you write | Examples |
|---|---|
| variables, fields, arrays, pointers | `total`, `shape->corner.x`, `grid[1][2]`, `*p`, `&n`, `p[3]` |
| arithmetic, comparisons, bits, logic | `a + b * 2`, `n % 4 == 0`, `x & 0xff`, `x << 2 \| 1`, `a && !b` |
| floats | `ratio * 2`, `-wide`, `1.5e2`, `(int)(ratio * 3)` |
| conversions and sizes | `(char)n`, `(unsigned char)-1`, `(Point *)p`, `*(int *)0x20000000`, `sizeof(Item)`, `sizeof grid` |
| conditions and comma | `n > 2 ? a : b`, `(x = 1, x + 1)` |
| assignments and increments | `x = 5`, `total += 2`, `i++`, `--count`, `words[1] = 99`, `$r0 = 7` |
| function calls | `fib(6)`, `add(2, 3)`, `op(3, 4)` through a function pointer |
| registers | `$r0` … `$r12`, `$sp`, `$lr`, `$pc` |
| characters | `'A'`, `'\n'`, `'\x41'` |

An assignment or a call **modifies the device**: the app then continues with these values, and the history for
[going back in time](./debug-in-emulator.md#going-back-in-time) starts again from there. A call runs the function on the device (at most 50 million
instructions) and then restores the processor: the registers and the stack are those from before, the memory keeps the effects of the function. Breakpoints
set in the called function do not interrupt the call.

Types are named as in the program: `int`, `unsigned char`, `Point`, `struct Item`, `Kind`, `uint8_t`, with `*` for a pointer.

## In C++

Names are written as in the code: `shapes::Rect`, `Stack<int, 4>`, `shapes::Shape::counter`. Function names are readable
(`Stack<int, 4>::push`, not `_ZN5StackIiLi4EE4pushERKi`) and `break` accepts the full name or its end: `break Rect::grow`.

```
rect                        {<Shape> = {_vptr.Shape = 0x9057098c, name_ = 0x90570960 "rect", color_ = Green, id_ = 1}, origin_ = {x = 1, y = 2}, width_ = 3, height_ = 4}
rect.area()                 12                              (virtual method, through the virtual function table)
list[1]->area()             25                              (a base class pointer: the method of the actual class)
rect.grow(2)                <void>
(shapes::Rect *)list[0]     0x2003efa0
shapes::Shape::counter      2                               (static member)
combine(1, 2)               3     combine(1, 2, 3)  6     combine(1.5f, 2.0f)  3.0    (overloads)
size_                       0                               (inside a member function: this->size_)
```

- a **base class** is shown as a `<Shape>` field; its fields are read directly (`rect.id_`);
- a **reference** (`int &`) is read as the object it refers to;
- a **strongly typed enumeration** (`enum class`) is shown by the name of its values;
- a member function **defined in the class and never called** is not compiled: calling it gives "the method does not exist in the program".

## In Rust

```
*self                       Circle {center = {x = 1, y = 2}, radius = 2}      (an enumeration: the active variant and its fields)
shapes                      {Circle {…}, Rect {corner = {x = 0, y = 0}, width = 3, height = 4}, Empty}
counter                     {count = 5, step = 5}
counter.advance()           5                                (a method: Type::method on the object)
self.count                  0                                (self is a reference: it is followed through)
main::GLOBAL_TOTAL          0                                (a global variable, by its full name or its short name)
factorial(5)                120
items                       {data_ptr = 0x2003efb0, length = 4}   (a slice: its pointer and its length)
```

Functions are called by their full name (`main::Counter::advance`); `break` also accepts the short name (`break advance`). A
trait method (`<main::Shape as main::Area>::area`) is called on the object: `shape.area()`.

## What does not work (yet)

- a function call **whose result is a structure or an array** (a Rust value such as `Option<u32>`, a C++ object returned by value):
  the function is run, but the result is not shown;
- **structure arguments** of a call, and more than sixteen floats;
- **string literals** in an expression (`"text"`): they have no address in the app;
- in C++, **inline member functions that are never used**, and templates that the program has not instantiated;
- code built with `-O2`: optimized-out variables (`<optimized out>`), inline functions without their own frame, lines that jump.
