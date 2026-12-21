# web

The nwasabi web interface (Vue 3 + Vite). It is built automatically when the server is compiled
(`cargo build`, `cargo install --path .`): the `build.rs` script takes care of it, and the result is
embedded in the `nwasabi` binary.

## What the machine needs

- Rust with `rustup` (the script installs the `wasm32-unknown-unknown` target itself);
- Node.js and `npm` (version 18 or newer); the dependencies of `web/package.json` are
  installed by `npm ci` on the first run.

## Building without Node

`NWASABI_NO_WEB=1 cargo build` builds a server without the interface: it shows a page that explains
how to get it. The command line (`--no-default-features --features cli`) and the WebAssembly module
never need Node.

## Working on the interface

`just emulator` (aliases `emu`, `web`) builds the WebAssembly module then the site in `web/dist/`
(ignored by git), skipping what is already up to date. `npm run dev` runs Vite with hot
reload; it reads the module built by `just build-wasm`. `just docs` assembles the documentation
site (VitePress) that contains this emulator at `/emulator/`.
