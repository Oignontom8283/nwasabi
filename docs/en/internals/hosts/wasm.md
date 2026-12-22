---
title: "The WebAssembly module"
description: "The extern C interface of Nwasabi's wasm module (allocation, JSON request, pixels), the build options (SIMD, bulk-memory, LTO, wasm-opt) and parity with the native version."
---

# The WebAssembly module

::: tip In short
The WebAssembly module exposes only **a few functions**: reserve a buffer, send a JSON request, read the response and the pixels. Everything else goes through this protocol.
:::


`src/wasm.rs` is all that JavaScript sees. **No `wasm-bindgen`**: the exchange goes through the module's memory, with a few `extern "C"` functions.

| Function | Role |
|---|---|
| `nwasabi_alloc(len) -> *mut u8` | reserves `len` bytes in the module's memory |
| `nwasabi_free(ptr, len)` | frees them (same size) |
| `nwasabi_request(ptr, len) -> usize` | handles the JSON request of `len` bytes written at `ptr` and returns the **length of the response** |
| `nwasabi_response_ptr() -> *const u8` | address of the last response (valid until the next request) |
| `nwasabi_framebuffer_ptr() -> *const u16` | address of the screen pixels (RGB565, 320×240) or 0 without a device; **changes when a new device is created** |
| `nwasabi_framebuffer_len() -> usize` | number of pixels |

A typical call: JavaScript writes the UTF-8 request into a buffer obtained from `alloc`, calls `request`, reads the response at `response_ptr`. The requests and responses are those of `Session`. The **screen is read without JSON**, directly from memory.
A WebAssembly module runs on a single thread only: the state (`Session`) is a `thread_local`.

### A request, end to end

```mermaid
sequenceDiagram
  participant JS as JavaScript
  participant W as WebAssembly module
  JS->>W: nwasabi_alloc(n) → pointer p
  JS->>W: write the JSON request (UTF-8) to memory at p
  JS->>W: nwasabi_request(p, n) → length L
  W->>W: Session::handle(request)
  JS->>W: nwasabi_response_ptr() → q
  JS->>W: read L bytes at q (the JSON response)
  JS->>W: nwasabi_free(p, n)
  Note over JS,W: the screen is read without JSON:<br/>nwasabi_framebuffer_ptr() then read 320×240 16-bit words
```

## Build

```text
RUSTFLAGS="-C target-feature=+simd128,+bulk-memory"
cargo build --lib --profile wasm --no-default-features --features wasm --target wasm32-unknown-unknown
wasm-opt -O3 --enable-simd --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals
```

- **SIMD and bulk memory copies**: the pixel and copy loops are vectorized (about 20% faster on an app that draws a lot). All current browsers have them (Chrome 91, Firefox 89, Safari 16.4).
- **`wasm` profile**: inherits from `release`, `opt-level = 3`, **LTO**, `codegen-units = 1`, `panic = "abort"`.
- **Binaryen** (`wasm-opt`, npm package `binaryen`) rewrites the module after compilation: dead code, duplicates, shorter operations; about 10% smaller, without changing what the module does.
- The crate has two types: `rlib` (binaries and tests) and `cdylib` (the module, with the `wasm` feature).

## Native / WebAssembly parity

The same core runs in both: the **parity tests** (`tests/wasm/parity.mjs`) run the same requests natively and in WebAssembly and compare the checksums of the screen, of the instruction count and of the stops ([Verification](../verification/index.md)).

## In the code

| Where | What |
|---|---|
| [`nwasabi_alloc`](code:src/wasm.rs#nwasabi_alloc), [`nwasabi_free`](code:src/wasm.rs#nwasabi_free) | reserve and free a buffer |
| [`nwasabi_request`](code:src/wasm.rs#nwasabi_request), [`nwasabi_response_ptr`](code:src/wasm.rs#nwasabi_response_ptr) | request and response |
| [`nwasabi_framebuffer_ptr`](code:src/wasm.rs#nwasabi_framebuffer_ptr), [`nwasabi_framebuffer_len`](code:src/wasm.rs#nwasabi_framebuffer_len) | the pixels |
| [`Nwasabi`](code:packages/js/src/nwasabi.ts#Nwasabi) | the JavaScript wrapper of the module |
| [`justfile`: `build-wasm`](code:justfile#build-wasm) | the compilation and `wasm-opt` |
| [`Cargo.toml`: `wasm` profile](code:Cargo.toml#~[profile.wasm]) | LTO, `panic = "abort"` |
| [`parity.mjs`](code:tests/wasm/parity.mjs) | parity with native |

## Why not `wasm-bindgen`

The need is tiny: six functions, bytes and integers. `wasm-bindgen` adds a generator, a JavaScript glue module and a build dependency for services (rich types, objects) that we have no use for. With **JSON through memory**, the module can be used as is from the browser, Node.js or any WebAssembly host, and the JavaScript glue (`nwasabi.ts`) fits in one readable file.

The **screen pointer** exists because the screen is the only large and frequent piece of data (150 KiB per frame): serializing it to JSON would be a mistake. JavaScript reads the pixels **directly** from the module's memory.

## To modify

- **Export a new function**: `#[unsafe(no_mangle)] pub extern "C"` in `wasm.rs`, with a `# Safety` comment if it takes a pointer; read it on the JavaScript side in [`nwasabi.ts`](code:packages/js/src/nwasabi.ts). Prefer **a new session command**: it works everywhere without exporting anything.
- **Change the build options**: `justfile` (`build-wasm`) **and** [`build.rs`](code:build.rs) (`WASM_FEATURES`), which must stay identical, otherwise the server embeds a different module from the one on the site.
- **After a change to the module**: `just test-wasm` (parity, pacing, states).
