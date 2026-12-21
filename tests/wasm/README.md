# tests/wasm

Tests of the WebAssembly version of nwasabi. They run with Node.js: no browser
is needed.

Principle: the same `.nwa` application is run once by the native version and once
by the WebAssembly version. Both must produce exactly the same screen. The reference
fingerprints produced by the native version are in `tests/golden/screens.tsv`.

Run: `just test-wasm` (protocol, files, settings) or `just test-wasm <folder of .nwa files>`
(with screen parity on a few applications). The module is built by
`just build-wasm`; `NWASABI_WASM` lets you point to another one.

Cargo does not look in this folder (it only takes `tests/*.rs`): these tests run
separately from `cargo test`.
