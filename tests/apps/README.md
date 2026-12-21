# Test applications in C

Tiny `.nwa` applications, written in C, that do nothing useful: they check that a **real file produced
by a compiler** goes through the whole emulator chain (reading, linking, execution) and that the
instructions GCC picks give the right results.
They are run by `tests/emulator_apps.rs`.

| Source | What it checks |
|---|---|
| `src/integer.c` | division, long multiplications, bit fields, rotations, `rev`, `clz`, branch table |
| `src/float.c` | single precision: `vadd`, `vmul`, `vdiv`, `vsqrt`, `vfma`, conversions, unordered comparisons |
| `src/keys.c` | colours the screen according to the pressed keys (arrows, OK): used for end-to-end tests of the key mapping |
| `src/exclusive_flash.c` | `ldrex` in flash: accepted |
| `src/exclusive_ram.c` | `ldrex` on the stack: BusFault, as on the calculator |
| `src/debugme.c` | compiled with `-O0 -g`: functions, parameters, locals, structure, array, enumeration, recursion, nested block; used by the source code debugger tests (`tests/debugger.rs`) |
| `src/aux_flash.c` | reads auxiliary data in flash (a table, a program) and runs its code; `tests/apps_flash.rs` provides them through a `.nfd` |
| `src/flash_rw.c` | erases and programs the flash as KhiCAS does (system calls 30 and 32), checks that the firmware is protected |
| `src/modifiers.c` | reads and writes the shift and alpha state (system calls 26 and 28) |

Each application checks itself (`CHECK` macro) and returns `0` if all is well, otherwise the line number
of the first failed check.

## Files of the other formats

`bin/` does not hold only `.nwa` files: `build.sh` also builds, with `nwasabi-cli`, one file of each Nwasabi format, which the
tests load (`tests/fixtures.rs`, `tests/apps_flash.rs`). They are versioned like the `.nwa` files.

| File | Format | What it checks |
|---|---|---|
| `aux_flash.nfd` | auxiliary flash data | `aux_flash.nwa` reads a table there and runs code |
| `aux_flash.nds` | state | a run in progress, resumed with its auxiliary data |
| `keys.nds` | state | resuming gives exactly the same result as the continuous run |
| `keys.nrp`, `flash_rw.nrp`, `debugme.nrp` | recording | replaying gives the same stops, instructions and screens |
| `files.nfs` | calculator files | loading, reading, keeping in a state |

The key mappings (`.nmk`) have their own folder, `tests/nmk/`, with the expected result of each. `nwasabi-cli check bin/*` checks
all of them (build.sh does it at the end).

## The `.nwa` files are versioned

The binaries in `bin/` are in the repository: **there is no need to recompile them** to run
the tests. They are only rebuilt when a source changes.

```sh
just build-test-apps
```

This requires installing yourself:

- a C compiler for Cortex-M7, `arm-none-eabi-gcc` (variable `CC` to use another one);
- [`nwlink`](https://www.npmjs.com/package/nwlink), which `npx` downloads if needed (variable `NWLINK`
  to point to a local installation).

The sources are compiled with `-O2` (the first line of a source can add its options: `// CFLAGS: -O0 -g`), without a standard library: a test application must not
depend on an outside function (no double precision, no 64-bit division).

## Adding an application

1. Create `src/name.c` (include `app.h`, declare `TEST_APP("Name");`, use `CHECK`).
2. `just build-test-apps`.
3. Add a test in `tests/emulator_apps.rs` that runs `run("name")`.
