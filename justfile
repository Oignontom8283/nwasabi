# Project recipes. `just` with no argument lists the available recipes.

set shell := ["bash", "-euo", "pipefail", "-c"]

# WebAssembly target used for the browser and for the tests under Node.js.
wasm_target := "wasm32-unknown-unknown"

# Lists the recipes.
default:
    @just --list

# --- Build ------------------------------------------------------------------

# Builds the `nwasabi` web server (feature `serve`, the default).
build-server:
    cargo build --bin nwasabi

# Builds the native test tool `nwasabi-cli` (feature `cli`).
build-cli:
    cargo build --no-default-features --features cli --bin nwasabi-cli

# Builds the library as WebAssembly (without the binaries). SIMD and bulk copies: same options as `build.rs`.
build-wasm:
    RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128,+bulk-memory" cargo build --lib --profile wasm --no-default-features --features wasm --target {{wasm_target}}
    @# Binaryen rewrites the module (dead code, duplicates, shorter operations): about 10% smaller, without changing what it does.
    @if [ -x node_modules/.bin/wasm-opt ]; then node_modules/.bin/wasm-opt -O3 --enable-simd --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals {{wasm_file}} -o {{wasm_file}}; else echo "binaryen missing (npm ci): module not optimized"; fi

# Builds everything that can be built: server, CLI and WebAssembly.
build-all: build-server build-cli build-wasm

# Prepares the example page: copies the WebAssembly module and the built @nwasabi/js next to the page.
example: build-wasm build-js
    cp target/{{wasm_target}}/wasm/nwasabi.wasm example/nwasabi.wasm
    rm -rf example/js && cp -r packages/js/dist example/js

# Prepares the example page, then serves it at http://localhost:8000/ (can be run from any folder).
example-serve: example
    python3 -m http.server -d {{justfile_directory()}}/example 8000

# --- Web emulator and documentation site -----------------------------------
# The recipes that start a site (`emulator`, `docs`) use Vite/VitePress in development mode; those that
# build (`build-emulator`, `build-docs`) compile in release mode. Each recipe relies on the previous ones
# and skips what is already up to date: run again without any change, it rebuilds nothing; if a step is
# missing or out of date, it redoes it.

wasm_file := "target/" + wasm_target + "/wasm/nwasabi.wasm"

# Installs the npm packages of a folder if they are missing or if the lock file changed (the npm
# workspaces are all at the root: `npm-install "."`).
[private]
npm-install dir:
    @cd {{dir}} && if [ ! -d node_modules ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then npm ci --no-audit --no-fund; fi

# Builds @nwasabi/js (TypeScript) into packages/js/dist.
[private]
build-js: (npm-install ".")
    @if [ ! -f packages/js/dist/index.js ] || [ -n "$(find packages/js/src packages/js/package.json packages/js/tsconfig.json -newer packages/js/dist/index.js | head -n 1)" ]; then npm run build -w @nwasabi/js; else echo "@nwasabi/js up to date"; fi

# Builds the WebAssembly module, @nwasabi/js, then the emulator (web/) in release mode into web/dist, without running it.
build-emulator: build-wasm build-js
    @cd web && if [ ! -f dist/index.html ] || [ -n "$(find src index.html vite.config.ts package.json ../packages/js/dist ../{{wasm_file}} -newer dist/index.html | head -n 1)" ]; then npm run build; else echo "emulator up to date (web/dist)"; fi

alias build-emu := build-emulator

# Runs the emulator alone in the browser (Vite in development mode, hot reload), as `nwasabi` serves it.
emulator: build-wasm build-js
    cd web && npm run dev -- --open

alias emu := emulator
alias web := emulator

# Copies the logos from `assets/logo/` into the documentation site (VitePress only serves `docs/public/`).
[private]
docs-logos:
    @mkdir -p docs/public && for f in logo logo-bordered; do cmp -s assets/logo/$f.svg docs/public/$f.svg || cp assets/logo/$f.svg docs/public/$f.svg; done

# Puts the emulator (built in release mode) into the documentation site, at /emulator/.
[private]
docs-emulator: build-emulator docs-logos
    @if [ ! -f docs/public/emulator/index.html ] || [ web/dist/index.html -nt docs/public/emulator/index.html ]; then rm -rf docs/public/emulator && mkdir -p docs/public && cp -r web/dist docs/public/emulator; else echo "emulator already in the documentation"; fi

# `SITE_BASE=/subfolder/ just build-docs` for a site published somewhere other than the root of a domain (nwasabi.org is at the root).
# Builds the complete static site (VitePress + emulator at /emulator/) into docs/.vitepress/dist.
build-docs: docs-emulator (npm-install ".")
    @cd docs && if [ ! -f .vitepress/dist/index.html ] || [ -n "$(find . \( -path ./node_modules -o -path ./.vitepress/dist -o -path ./.vitepress/cache \) -prune -o -type f -newer .vitepress/dist/index.html -print 2>/dev/null | head -n 1)" ]; then npm run build; else echo "documentation up to date (docs/.vitepress/dist)"; fi

alias build-doc := build-docs

# Builds the documentation site with an already built emulator, without compiling the core: `emulator` is a folder
# like `web/dist`, for example the emulator attached to a release (this is what the site publication does).
build-docs-with emulator: docs-logos (npm-install ".")
    rm -rf docs/public/emulator && mkdir -p docs/public && cp -r "{{emulator}}" docs/public/emulator
    cd docs && npm run build

# Runs the documentation site (VitePress in development mode); its emulator at /emulator/ is the release version.
docs: docs-emulator (npm-install ".")
    cd docs && npm run dev -- --open

alias doc := docs

# --- npm packages --------------------------------------------------------------

# Prepares @nwasabi/js and @nwasabi/wasm (TypeScript build, .wasm module copied); publishes nothing.
build-npm: build-wasm (npm-install ".")
    npm run build -w @nwasabi/js
    npm run build -w @nwasabi/wasm
    npm run copy-files -w @nwasabi/wasm

# Shows what the npm packages would contain, without writing or publishing anything.
pack-npm: build-npm
    npm pack --dry-run -w @nwasabi/js -w @nwasabi/wasm

# --- Running ----------------------------------------------------------------

# Runs the native test tool: `just cli run app.nwa --json`.
cli *args:
    cargo run --quiet --no-default-features --features cli --bin nwasabi-cli -- {{args}}

# Runs the web server: `just serve --nwa app.nwa --port 8080`.
serve *args:
    cargo run --quiet --bin nwasabi -- {{args}}

# --- Quality and tests ------------------------------------------------------

# Checks the formatting without changing anything.
fmt-check:
    cargo fmt --check

# Formats the code.
fmt:
    cargo fmt

# Runs clippy on all targets and features, rejecting warnings.
clippy:
    cargo clippy --all-targets --all-features -- -D warnings

# Generates the @nwasabi/js API reference from its comments (packages/js/api, ignored by git).
api-js: (npm-install ".")
    npm run docs -w @nwasabi/js

# Runs the native tests (architecture of the host machine). If the local/nwa folder exists, the third-party .nwa files it contains
# are tested too; otherwise (or if NWASABI_CORPUS points to nothing), these tests are skipped with a message. `NWASABI_REQUIRE_CORPUS=1` makes them mandatory (and an app without a reference becomes an error).
test:
    cargo test --all-features

# Runs the web interface tests (vitest, simulated DOM: no browser). `cd web && npx vitest run -u` updates the reference structures after an intended change.
test-web: (npm-install ".")
    cd web && npm run lint && npm test

# Runs the native tests with a corpus of .nwa apps of your choice (a folder of .nwa files), instead of local/nwa.
test-corpus corpus:
    NWASABI_REQUIRE_CORPUS=1 NWASABI_CORPUS={{corpus}} cargo test --all-features

# Tests the WebAssembly module under Node.js. The tests that need third-party .nwa files use the local/nwa folder if it exists
# (or the one given: `just test-wasm path/to/corpus`) and are skipped with a message otherwise (`NWASABI_REQUIRE_CORPUS=1` makes them mandatory).
test-wasm corpus="": build-wasm build-js
    NWASABI_CORPUS={{corpus}} node tests/wasm/parity.mjs
    NWASABI_CORPUS={{corpus}} node tests/wasm/player.mjs
    NWASABI_CORPUS={{corpus}} node tests/wasm/node.mjs
    node tests/wasm/flash.mjs
    node tests/wasm/debug.mjs
    NWASABI_CORPUS={{corpus}} node tests/wasm/speed.mjs
    node tests/wasm/keymap.mjs
    node tests/wasm/state.mjs
    node tests/wasm/step.mjs
    NWASABI_CORPUS={{corpus}} node tests/wasm/data.mjs
    node tests/web/locales.mjs
    node tests/web/scan.mjs
    node tests/web/snapshot.mjs
    node tests/web/faultregs.mjs
    node tests/web/gdbconsole.mjs
    node tests/web/thumbdocs.mjs
    node tests/web/selection.mjs

# Checks the TypeScript types of the web interface (web/src, Vue and strict TypeScript).
typecheck-web: build-js
    cd web && npm run typecheck

# Rebuilds the C test apps (tests/apps/src → tests/apps/bin). Needs arm-none-eabi-gcc and
# nwlink (`npx` downloads it); only do it when changing the sources, the .nwa files are versioned.
build-test-apps:
    tests/apps/build.sh

# Regenerates the linking reference results after an intended change.
update-golden corpus:
    NWASABI_UPDATE_GOLDEN=1 NWASABI_CORPUS={{corpus}} cargo test --test link_corpus --test emulator_corpus

# FAST sequence before proposing a change: formatting, clippy, native tests, WebAssembly. To check everything, see `check-all`.
ci: version-check fmt-check clippy test build-wasm build-js typecheck-web

# Contents: formatting, clippy, build of everything (server, CLI, WebAssembly), all the Rust tests (including the C test
# apps, the QEMU vectors and the reference files), WebAssembly tests under Node.js, web emulator, documentation site
# and contents of the npm packages. The tests that need third-party .nwa files (parity, references) use local/nwa if it
# exists, or the folder given (`just check-all path/to/corpus`), and are otherwise skipped with a message (`NWASABI_REQUIRE_CORPUS=1` makes them mandatory). Does not rebuild the C test apps
# (see `build-test-apps`) and publishes nothing.
# FULL CHECK, LONG: checks everything (quality, tests, builds, web, docs, npm). See `ci` for the fast version.
check-all corpus="": version-check fmt-check clippy typecheck-web build-all (test-all corpus) (test-wasm corpus) build-emulator build-docs pack-npm
    @echo "check-all: everything is checked"

# Native tests, with the corpus if given (otherwise local/nwa if it exists, otherwise these tests are skipped with a message).
[private]
test-all corpus="":
    @if [ -n "{{corpus}}" ]; then just test-corpus "{{corpus}}"; else just test; fi

# --- Cleanup ----------------------------------------------------------------

# Deletes the build files.
clean:
    cargo clean

    rm -rf node_modules web/node_modules docs/node_modules
    rm -rf web/dist packages/js/dist packages/wasm/dist docs/.vitepress/dist docs/public/emulator
    rm -rf tests/apps/build

    rm -rf ./example/nwasabi.wasm ./example/js

# --- Release ----------------------------------------------------------------

# Prepares in target/release-files/ the files of a release that do not depend on the system: the WebAssembly module,
# the web emulator and the documentation site (.zip archives), the npm packages (.tgz). The binaries are built separately,
# one per system (see .github/workflows/release.yml). Publishes nothing.
release-files: build-emulator build-npm
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(node tools/version.mjs current)
    out=target/release-files
    rm -rf "$out" && mkdir -p "$out"
    zip() { python3 -c 'import sys, zipfile, pathlib; root = pathlib.Path(sys.argv[2]); z = zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED); [z.write(f, f.relative_to(root)) for f in sorted(root.rglob("*")) if f.is_file()]' "$1" "$2"; }
    cp {{wasm_file}} "$out/nwasabi-$version.wasm"
    zip "$out/nwasabi-emulator-$version.zip" web/dist
    just build-docs-with web/dist
    zip "$out/nwasabi-docs-$version.zip" docs/.vitepress/dist
    npm pack -w @nwasabi/js -w @nwasabi/wasm --pack-destination "$out" >/dev/null
    ls -l "$out"

# --- Version ----------------------------------------------------------------

# Checks that the crate, the npm packages and the documentation examples all have the same version.
version-check:
    node tools/version.mjs check

# Level: patch (or fix) 1.2.3 → 1.2.4, minor → 1.3.0, major → 2.0.0, or an exact version (`just version 0.101.0`).
# Default message: `chore(version): X.Y.Z`.
# Refuses to run if there are uncommitted changes (the commit must contain only the version change).
# Creates no tag and pushes nothing: the tag is born with the release, written by hand on GitHub.
# Moves to the next version everywhere and commits it: `just version minor`, `just version patch "commit message"`.
version level message="":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -n "$(git status --porcelain)" ]; then
        echo "version: some changes are not committed; commit them or set them aside first." >&2
        exit 1
    fi
    new=$(node tools/version.mjs bump {{quote(level)}})
    # The reference transcript of the protocol contains the exported state, which quotes the version (`created_by`).
    INSTA_UPDATE=always cargo test --quiet --test protocol_golden >/dev/null
    node tools/version.mjs check
    message={{quote(message)}}
    git add -A
    git commit --quiet -m "${message:-chore(version): $new}"
    echo "version $new committed; nothing is pushed"
