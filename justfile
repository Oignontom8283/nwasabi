# Recettes du projet. `just` sans argument liste les recettes disponibles.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Cible WebAssembly utilisée pour le navigateur et pour les tests sous Node.js.
wasm_target := "wasm32-unknown-unknown"

# Liste les recettes.
default:
    @just --list

# --- Compilation ------------------------------------------------------------

# Compile le serveur web `nwasabi` (feature `serve`, par défaut).
build-server:
    cargo build --bin nwasabi

# Compile l'outil de test natif `nwasabi-cli` (feature `cli`).
build-cli:
    cargo build --no-default-features --features cli --bin nwasabi-cli

# Compile la bibliothèque en WebAssembly (sans les binaires). SIMD et copies en bloc : mêmes options que `build.rs`.
build-wasm:
    RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128,+bulk-memory" cargo build --lib --profile wasm --no-default-features --features wasm --target {{wasm_target}}
    @# Binaryen réécrit le module (code mort, doublons, opérations plus courtes) : environ 10 % de moins, sans changer ce qu'il fait.
    @if [ -x node_modules/.bin/wasm-opt ]; then node_modules/.bin/wasm-opt -O3 --enable-simd --enable-bulk-memory --enable-sign-ext --enable-nontrapping-float-to-int --enable-mutable-globals {{wasm_file}} -o {{wasm_file}}; else echo "binaryen absent (npm ci) : module non optimisé"; fi

# Compile tout ce qui peut l'être : serveur, CLI et WebAssembly.
build-all: build-server build-cli build-wasm

# Prépare la page d'exemple : copie le module WebAssembly et @nwasabi/js (compilé) à côté de la page.
example: build-wasm build-js
    cp target/{{wasm_target}}/wasm/nwasabi.wasm example/nwasabi.wasm
    rm -rf example/js && cp -r packages/js/dist example/js

# Prépare la page d'exemple puis la sert sur http://localhost:8000/ (à lancer de n'importe quel dossier).
example-serve: example
    python3 -m http.server -d {{justfile_directory()}}/example 8000

# --- Émulateur web et site de documentation ---------------------------------
# Les recettes qui lancent un site (`emulator`, `docs`) utilisent Vite/VitePress en développement ; celles
# qui construisent (`build-emulator`, `build-docs`) compilent en release. Chaque recette s'appuie sur les
# précédentes et saute ce qui est déjà à jour : relancée sans changement, elle ne reconstruit rien ; si une
# étape manque ou est périmée, elle la refait.

wasm_file := "target/" + wasm_target + "/wasm/nwasabi.wasm"

# Installe les paquets npm d'un dossier s'ils manquent ou si le fichier de verrouillage a changé (les
# workspaces npm sont tous à la racine : `npm-install "."`).
[private]
npm-install dir:
    @cd {{dir}} && if [ ! -d node_modules ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then npm ci --no-audit --no-fund; fi

# Compile @nwasabi/js (TypeScript) dans packages/js/dist.
[private]
build-js: (npm-install ".")
    @if [ ! -f packages/js/dist/index.js ] || [ -n "$(find packages/js/src packages/js/package.json packages/js/tsconfig.json -newer packages/js/dist/index.js | head -n 1)" ]; then npm run build -w @nwasabi/js; else echo "@nwasabi/js à jour"; fi

# Compile le module WebAssembly, @nwasabi/js puis l'émulateur (web/) en release dans web/dist, sans le lancer.
build-emulator: build-wasm build-js
    @cd web && if [ ! -f dist/index.html ] || [ -n "$(find src index.html vite.config.ts package.json ../packages/js/dist ../{{wasm_file}} -newer dist/index.html | head -n 1)" ]; then npm run build; else echo "émulateur à jour (web/dist)"; fi

alias build-emu := build-emulator

# Lance l'émulateur seul dans le navigateur (Vite en développement, rechargement à chaud), comme `nwasabi` le sert.
emulator: build-wasm build-js
    cd web && npm run dev -- --open

alias emu := emulator
alias web := emulator

# Copie les logos de `assets/logo/` dans le site de documentation (VitePress ne sert que `docs/public/`).
[private]
docs-logos:
    @mkdir -p docs/public && for f in logo logo-bordered; do cmp -s assets/logo/$f.svg docs/public/$f.svg || cp assets/logo/$f.svg docs/public/$f.svg; done

# Place l'émulateur (compilé en release) dans le site de documentation, à l'adresse /emulator/.
[private]
docs-emulator: build-emulator docs-logos
    @if [ ! -f docs/public/emulator/index.html ] || [ web/dist/index.html -nt docs/public/emulator/index.html ]; then rm -rf docs/public/emulator && mkdir -p docs/public && cp -r web/dist docs/public/emulator; else echo "émulateur déjà dans la documentation"; fi

# `SITE_BASE=/sous-dossier/ just build-docs` pour un site publié ailleurs qu'à la racine d'un domaine (nwasabi.org l'est).
# Construit le site statique complet (VitePress + émulateur à /emulator/) dans docs/.vitepress/dist.
build-docs: docs-emulator (npm-install ".")
    @cd docs && if [ ! -f .vitepress/dist/index.html ] || [ -n "$(find . \( -path ./node_modules -o -path ./.vitepress/dist -o -path ./.vitepress/cache \) -prune -o -type f -newer .vitepress/dist/index.html -print 2>/dev/null | head -n 1)" ]; then npm run build; else echo "documentation à jour (docs/.vitepress/dist)"; fi

alias build-doc := build-docs

# Construit le site de documentation avec un émulateur déjà construit, sans compiler le cœur : `emulator` est un dossier
# comme `web/dist`, par exemple l'émulateur joint à une release (c'est ce que fait la publication du site).
build-docs-with emulator: docs-logos (npm-install ".")
    rm -rf docs/public/emulator && mkdir -p docs/public && cp -r "{{emulator}}" docs/public/emulator
    cd docs && npm run build

# Lance le site de documentation (VitePress en développement) ; son émulateur à /emulator/ est la version release.
docs: docs-emulator (npm-install ".")
    cd docs && npm run dev -- --open

alias doc := docs

# --- Paquets npm ---------------------------------------------------------------

# Prépare @nwasabi/js et @nwasabi/wasm (compilation TypeScript, module .wasm copié) ; ne publie rien.
build-npm: build-wasm (npm-install ".")
    npm run build -w @nwasabi/js
    npm run build -w @nwasabi/wasm
    npm run copy-files -w @nwasabi/wasm

# Montre ce que contiendraient les paquets npm, sans rien écrire ni publier.
pack-npm: build-npm
    npm pack --dry-run -w @nwasabi/js -w @nwasabi/wasm

# --- Lancement --------------------------------------------------------------

# Lance l'outil de test natif : `just cli run app.nwa --json`.
cli *args:
    cargo run --quiet --no-default-features --features cli --bin nwasabi-cli -- {{args}}

# Lance le serveur web : `just serve --nwa app.nwa --port 8080`.
serve *args:
    cargo run --quiet --bin nwasabi -- {{args}}

# --- Qualité et tests -------------------------------------------------------

# Vérifie le formatage sans rien modifier.
fmt-check:
    cargo fmt --check

# Formate le code.
fmt:
    cargo fmt

# Lance clippy sur toutes les cibles et features, en refusant les avertissements.
clippy:
    cargo clippy --all-targets --all-features -- -D warnings

# Génère la référence de l'API de @nwasabi/js depuis ses commentaires (packages/js/api, ignoré par git).
api-js: (npm-install ".")
    npm run docs -w @nwasabi/js

# Lance les tests natifs (architecture de la machine hôte). Si le dossier local/nwa existe, les .nwa de tiers qu'il contient
# sont aussi testés ; sinon (ou si NWASABI_CORPUS ne désigne rien), ces tests sont ignorés avec un message. `NWASABI_REQUIRE_CORPUS=1` les rend obligatoires (et une application sans référence devient une erreur).
test:
    cargo test --all-features

# Lance les tests de l'interface web (vitest, DOM simulé : aucun navigateur). `cd web && npx vitest run -u` met à jour les structures de référence après un changement voulu.
test-web: (npm-install ".")
    cd web && npm run lint && npm test

# Lance les tests natifs avec un corpus d'applications .nwa de son choix (dossier de fichiers .nwa), à la place de local/nwa.
test-corpus corpus:
    NWASABI_REQUIRE_CORPUS=1 NWASABI_CORPUS={{corpus}} cargo test --all-features

# Teste le module WebAssembly sous Node.js. Les tests qui demandent des .nwa de tiers utilisent le dossier local/nwa s'il existe
# (ou celui donné : `just test-wasm chemin/du/corpus`) et sont ignorés avec un message sinon (`NWASABI_REQUIRE_CORPUS=1` les rend obligatoires).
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

# Vérifie les types TypeScript de l'interface web (web/src, Vue et TypeScript strict).
typecheck-web: build-js
    cd web && npm run typecheck

# Recompile les applications de test en C (tests/apps/src → tests/apps/bin). Demande arm-none-eabi-gcc et
# nwlink (`npx` le télécharge) ; on ne le fait qu'en modifiant les sources, les .nwa sont versionnés.
build-test-apps:
    tests/apps/build.sh

# Régénère les résultats de référence de l'édition de liens après un changement voulu.
update-golden corpus:
    NWASABI_UPDATE_GOLDEN=1 NWASABI_CORPUS={{corpus}} cargo test --test link_corpus --test emulator_corpus

# Séquence RAPIDE avant de proposer un changement : formatage, clippy, tests natifs, WebAssembly. Pour tout vérifier, voir `check-all`.
ci: version-check fmt-check clippy test build-wasm build-js typecheck-web

# Contenu : formatage, clippy, compilation de tout (serveur, CLI, WebAssembly), tous les tests Rust (dont les applications
# de test en C, les vecteurs QEMU et les fichiers de référence), tests WebAssembly sous Node.js, émulateur web, site de
# documentation et contenu des paquets npm. Les tests qui demandent des .nwa de tiers (parité, références) utilisent local/nwa s'il
# existe, ou le dossier donné (`just check-all chemin/du/corpus`), et sont sinon ignorés avec un message (`NWASABI_REQUIRE_CORPUS=1` les rend obligatoires). Ne recompile pas les applications de test en C
# (voir `build-test-apps`) et ne publie rien.
# VÉRIFICATION INTÉGRALE, LONGUE : tout contrôler (qualité, tests, compilations, web, docs, npm). Voir `ci` pour la version rapide.
check-all corpus="": version-check fmt-check clippy typecheck-web build-all (test-all corpus) (test-wasm corpus) build-emulator build-docs pack-npm
    @echo "check-all : tout est vérifié"

# Tests natifs, avec le corpus s'il est donné (sinon local/nwa s'il existe, sinon ces tests sont ignorés avec un message).
[private]
test-all corpus="":
    @if [ -n "{{corpus}}" ]; then just test-corpus "{{corpus}}"; else just test; fi

# --- Ménage -----------------------------------------------------------------

# Supprime les fichiers de compilation.
clean:
    cargo clean

    rm -rf node_modules web/node_modules docs/node_modules
    rm -rf web/dist packages/js/dist packages/wasm/dist docs/.vitepress/dist docs/public/emulator
    rm -rf tests/apps/build

    rm -rf ./example/nwasabi.wasm ./example/js

# --- Release ----------------------------------------------------------------

# Prépare dans target/release-files/ les fichiers d'une release qui ne dépendent pas du système : le module WebAssembly,
# l'émulateur web et le site de documentation (archives .zip), les paquets npm (.tgz). Les binaires sont compilés à part,
# un par système (voir .github/workflows/release.yml). Ne publie rien.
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

# Vérifie que la crate, les paquets npm et les exemples de la documentation ont tous la même version.
version-check:
    node tools/version.mjs check

# Niveau : patch (ou fix) 1.2.3 → 1.2.4, minor → 1.3.0, major → 2.0.0, ou une version précise (`just version 0.101.0`).
# Message par défaut : `chore(version): X.Y.Z`.
# Refuse de tourner s'il y a des modifications non commitées (le commit ne doit contenir que le changement de version).
# Ne crée pas de tag et ne pousse rien : le tag naît avec la release, écrite à la main sur GitHub.
# Passe à la version suivante partout et la commite : `just version minor`, `just version patch "message du commit"`.
version level message="":
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -n "$(git status --porcelain)" ]; then
        echo "version : des modifications ne sont pas commitées ; les commiter ou les mettre de côté d'abord." >&2
        exit 1
    fi
    new=$(node tools/version.mjs bump {{quote(level)}})
    # La transcription de référence du protocole contient l'état exporté, qui cite la version (« created_by »).
    INSTA_UPDATE=always cargo test --quiet --test protocol_golden >/dev/null
    node tools/version.mjs check
    message={{quote(message)}}
    git add -A
    git commit --quiet -m "${message:-chore(version): $new}"
    echo "version $new commitée ; rien n'est poussé"
