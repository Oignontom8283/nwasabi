---
title: "Vérification"
description: "Comment Nwasabi est vérifié : vecteurs de test du processeur produits par QEMU, applications C de test, corpus de tiers, références, parité native et WebAssembly, GDB réel, tests du site."
---

# Vérification

::: tip En bref
On vérifie du plus petit au plus grand : une **instruction** contre QEMU, une **application** de test, des **applications de tiers**, le **WebAssembly** contre le natif, et un **vrai GDB**.
:::


Un émulateur n'a de valeur que s'il est juste. Les contrôles de Nwasabi sont à plusieurs étages, du plus petit (une instruction) au plus grand (une application de tiers, un vrai GDB). Aucun test ne dépend du réseau ni d'un fichier de NumWorks.

```mermaid
flowchart BT
  A["1. Une instruction<br/>vecteurs QEMU, tests unitaires"] --> B["2. Une application<br/>apps C qui se vérifient elles-mêmes"]
  B --> C["3. Des applications de tiers<br/>corpus : pas de faute, écran stable, image liée identique à ld"]
  C --> D["4. Le cœur par le haut<br/>session, formats, fichiers, débogueur"]
  D --> E["5. Natif contre WebAssembly<br/>parité, cadence du Player"]
  E --> F["6. Un vrai GDB<br/>gdb_real contre --gdb-headless"]
  F --> G["7. Le site<br/>types, traductions, liens, logique de l'interface"]
```

## 1. Le processeur contre QEMU

`tests/cpu/generate_vectors.py` écrit de petits programmes Thumb-2 qui enchaînent des **centaines de cas** par lot : chaque cas charge des valeurs initiales dans `r0`–`r11` et dans les drapeaux, exécute quelques instructions, puis recopie les registres,
`APSR` et un tampon de 64 octets dans une zone de résultats (`OUT = 0x2001_0000`). **QEMU** (machine `mps2-an500`, Cortex-M7) exécute le programme : c'est l'**oracle**. `tests/cpu_vectors.rs` rejoue les mêmes programmes sur `cpu::Cpu` et compare **octet pour octet**
(un marqueur `0x00C0FFEE` final détecte une exécution tronquée). Les valeurs initiales sont des valeurs limites (`0`, `1`, `0x7FFFFFFF`, `0x80000000`, `0xFFFFFFFF`, motifs `0x55555555`…) pour 60 % et aléatoires sinon, avec une graine fixe. Les lots flottants (`FP_CASE_WORDS = 62`) ajoutent
`FPSCR` et `s0`–`s31`. Les fichiers `.bin`, `.expected` et `.cases` (le texte de chaque cas, pour lire les différences) sont versionnés dans `tests/golden/cpu/` ; QEMU n'est nécessaire que pour **régénérer**.

`tests/cpu_independence.rs` vérifie que `src/cpu/` n'utilise rien d'autre dans la caisse. Les tests unitaires de `cpu/tests.rs` (655 lignes) couvrent les cas que les vecteurs ne couvrent pas : exceptions, exclusivité, blocs `IT`.

Une revue systématique de **tous les encodages** Thumb-2 de l'ARMv7E-M a été faite : le décodeur et le désassembleur reconnaissent la même chose, et tout ce que le Cortex-M7 ne sait pas faire (coprocesseurs, NEON, mode ARM) donne `Unimplemented`.

## 2. Applications de test compilées

`tests/apps/` contient de minuscules applications `.nwa` en **C** compilées par GCC (`just build-test-apps`, binaires versionnés dans `bin/`) qui **se vérifient elles-mêmes** (macro `CHECK`) : `integer.c` (division, multiplications longues, champs de bits, `rev`, `clz`, branchements de table),
`float.c` (simple précision), `keys.c`, `exclusive_flash.c` et `exclusive_ram.c` (`ldrex` accepté en flash, `BusFault` en RAM), `debugme.c` (pour le débogueur), `aux_flash.c` et `flash_rw.c` (données auxiliaires et programmation de la flash), `modifiers.c`. Elles prouvent qu'un vrai fichier
produit par un compilateur traverse **toute** la chaîne (lecture, liaison, exécution). Elles rendent 0 si tout va bien, sinon le numéro de la première ligne ratée.

## 3. Le corpus de tiers

Si le dossier `local/nwa` (ignoré par git) contient des `.nwa` de tiers, des tests les exploitent ; sinon ils sont **ignorés avec un message** sur la sortie d'erreur. `just test-corpus <dossier>` en donne un autre et rend le corpus **obligatoire** : sans lui, ou avec une application absente des références, les tests échouent. `NWASABI_REQUIRE_CORPUS=1` donne le même comportement à n'importe quelle commande (par exemple dans une intégration continue qui dispose d'un corpus).

| Test | Ce qu'il vérifie |
|---|---|
| `emulator_corpus` | aucune application ne s'arrête sur une **faute d'émulation** (instruction ou appel système inconnu, accès invalide) et l'écran après un nombre fixe d'instructions est **toujours le même** (`tests/golden/screens.tsv`) |
| `link_corpus` | la taille et le CRC-32 de l'**image liée** de chaque application, et ses adresses principales (`link_images.tsv`) ; ces images ont été confrontées à `arm-none-eabi-ld` avec le même script : **identiques octet pour octet** à la fusion des chaînes près |
| `corpus_elf`, `device_corpus` | lecture ELF de toutes les applications ; installation de chacune dans un appareil fabriqué |
| `debugger_corpus` | les informations de débogage de vraies applications se lisent sans erreur, leurs adresses se retrouvent dans la table des lignes |

`just update-golden <dossier>` régénère les références après un changement voulu.

## 4. Le cœur par le haut

Tests d'intégration natifs (`tests/*.rs`) : `emulator_apps`, `emulator_exclusive`, `emulator_fs`, `emulator_memory`, `emulator_nested`, `session`, `settings`, `flash`, `apps_flash`, `formats`, `fixtures` (un fichier de chaque format), `inspect_structures`, `link_synthetic` (objets fabriqués
par `ObjectWriter`), `cli`, `server`, `gdb`, `debugger` (23 tests : expressions, appels, C++, Rust, historique des expressions), `gdb_real`.

**`gdb_real`** lance un **vrai GDB** (`gdb-multiarch` ou `arm-none-eabi-gdb`, variable `NWASABI_GDB`) contre `nwasabi --gdb-headless` avec l'ELF de l'application : point d'arrêt sur une fonction, pile, variables, lignes de source, `finish`, `watch`. Il est ignoré sans GDB. Trois projets de test
(C, C++, Rust), compilés à la main, ont servi à valider l'ensemble des expressions et des commandes contre un vrai GDB.

### Les références enregistrées

Quatre fichiers de [`tests/golden/`](code:tests/golden/) gardent une **transcription complète** d'un comportement, pour qu'un remaniement du code soit prouvé sans effet : [`protocol.snap`](code:tests/golden/protocol.snap) (le protocole de session : chaque commande avec sa réponse exacte), [`gdb.snap`](code:tests/golden/gdb.snap) (une session GDB), [`disasm.snap`](code:tests/golden/disasm.snap) (le désassembleur sur tous les encodages Thumb) et [`errors.snap`](code:tests/golden/errors.snap) (le message de chaque erreur de la bibliothèque). Ils sont gérés par la bibliothèque [`insta`](https://crates.io/crates/insta) : un test qui échoue montre la **différence**, et `INSTA_UPDATE=always cargo test --test <nom>` réécrit le fichier après un changement voulu.

### Valeurs tirées au hasard et vitesse

[`proptests.rs`](code:src/cpu/proptests.rs) compare l'arithmétique, les indicateurs, les décalages, la multiplication et la division du processeur à un calcul de référence sur des valeurs tirées au hasard (avec les valeurs limites). Peu de cas par propriété : la suite reste rapide.
La **vitesse réelle** du processeur se mesure avec [`benches/cpu.rs`](code:benches/cpu.rs) (`cargo bench --bench cpu`, bibliothèque `divan`), qui n'est jamais lancé par `cargo test`.

## 5. Native contre WebAssembly

`tests/wasm/*.mjs` (sous Node.js, `just test-wasm`) exécutent le **module WebAssembly** : `parity.mjs` rejoue les mêmes requêtes qu'en natif et compare les sommes de contrôle de l'écran, du nombre d'instructions et des arrêts ; `player.mjs` et `speed.mjs` vérifient la cadence du `Player` ;
`state.mjs`, `step.mjs`, `debug.mjs`, `flash.mjs`, `data.mjs` et `keymap.mjs` couvrent les états, le pas à pas, le débogage du code source, la flash, les données externes et les mappings (parité avec `keymap/` en Rust).

## 6. Le site et l'interface

`tests/web/*.mjs` : logique pure sous Node.js (console GDB, sélection, GIF, instantanés, recherche de valeurs, registres de faute, descriptions d'instructions, lancement), plus `locales.mjs`, qui vérifie que **chaque clé de traduction utilisée existe** dans les deux langues, et qu'aucune clé n'est inutilisée.
`web/tests/` utilise `vitest` dans un DOM simulé (aucun navigateur) : la **structure HTML** d'un composant est enregistrée (`structure.test.ts`) pour que l'interface reste identique pendant un remaniement, et la logique de la palette de commandes est testée ; `just test-web` lance aussi `biome` sur le TypeScript. `just typecheck-web` (`vue-tsc`) vérifie les types ; `just build-docs` construit le site entier (VitePress, émulateur, schémas) et échoue sur un lien mort.

## Les commandes

| Recette | Contenu |
|---|---|
| `just ci` | accord des versions, formatage, clippy, tests natifs, WebAssembly, types de l'interface : **la séquence rapide** avant un changement |
| `just check-all [corpus]` | tout : en plus, compilation de tout, tests WebAssembly, émulateur, site de documentation, contenu des paquets npm |
| `just test`, `just test-wasm`, `just test-corpus` | les tests à part |

## L'intégration continue

Les mêmes recettes tournent sur GitHub (`.github/workflows/`) :

| Quand | Ce qui tourne |
|---|---|
| un push sur n'importe quelle branche | clippy |
| une pull request | clippy, formatage, accord des versions (`just version-check`), tous les tests natifs, WebAssembly et web : ce qu'il faut pour fusionner |
| un push sur `main` | la même chose, plus les fichiers d'une release (`just release-files`) et le paquet crates.io, construits sans rien publier |
| une release publiée | la même chose, puis les binaires de chaque système, la publication (crates.io, npm) et la mise en ligne du site |

Un nouveau push arrête les vérifications encore en cours pour la même branche. La CI n'a pas le corpus de tiers : ces tests y
sont ignorés, comme sur une machine sans `local/nwa`. Le test avec un vrai GDB y tourne (`gdb-multiarch` est installé).

## Ce qui n'est pas vérifié

Il n'y a pas de test **contre une vraie calculatrice** : la fidélité d'un comportement du système (par exemple l'ordre des événements d'un appui long, ou la valeur d'un appel d'information) vient de relevés. Le **temps** est un modèle (un cycle par instruction) : une comparaison de vitesse avec la vraie
puce n'a pas de sens. L'interface graphique n'a pas de test de bout en bout dans un navigateur : ils sont trop lourds pour la suite.

## Dans le code

| Dossier ou fichier | Contenu |
|---|---|
| [`tests/cpu/generate_vectors.py`](code:tests/cpu/generate_vectors.py) | le générateur de lots pour QEMU |
| [`tests/cpu_vectors.rs`](code:tests/cpu_vectors.rs), [`tests/cpu_independence.rs`](code:tests/cpu_independence.rs) | rejeu des lots, indépendance du processeur |
| [`tests/golden/`](code:tests/golden/) | références : vecteurs, écrans, images liées, transcriptions (`.snap`) |
| [`tests/protocol_golden.rs`](code:tests/protocol_golden.rs), [`tests/gdb_golden.rs`](code:tests/gdb_golden.rs), [`tests/disasm_golden.rs`](code:tests/disasm_golden.rs), [`tests/error_texts_golden.rs`](code:tests/error_texts_golden.rs) | les transcriptions |
| [`tests/apps/`](code:tests/apps/) | applications de test en C, sources et `.nwa` |
| [`tests/support/mod.rs`](code:tests/support/mod.rs) | aides communes |
| [`tests/session.rs`](code:tests/session.rs), [`tests/debugger.rs`](code:tests/debugger.rs), [`tests/gdb.rs`](code:tests/gdb.rs), [`tests/gdb_real.rs`](code:tests/gdb_real.rs) | session, débogueur, GDB |
| [`tests/emulator_corpus.rs`](code:tests/emulator_corpus.rs), [`tests/link_corpus.rs`](code:tests/link_corpus.rs) | le corpus de tiers |
| [`tests/wasm/`](code:tests/wasm/) | WebAssembly sous Node.js |
| [`tests/web/`](code:tests/web/) | logique de l'interface |
| [`justfile`](code:justfile) | `ci`, `check-all`, `test`, `test-wasm`, `test-corpus` |

## Pourquoi cet empilement

Une erreur dans un `add` fausse tous les programmes qui l'utilisent, et se voit à peine sur un écran : seul un oracle indépendant (QEMU) l'attrape. Une erreur dans l'éditeur de liens décale toute l'application : seule une comparaison d'**image liée** la révèle. Une erreur de **parité** entre natif et WebAssembly ne se voit pas dans le natif. Chaque étage attrape ce que les autres laissent passer ; aucun ne suffit seul.

Les **références** (`golden`) sont versionnées avec le code : changer un comportement en changeant la référence **sans l'expliquer** est ce que la relecture doit refuser.

## Pour modifier

- **Un nouveau test d'instruction** : un `cases_*` dans [`generate_vectors.py`](code:tests/cpu/generate_vectors.py) ; relancer avec QEMU (`python3 tests/cpu/generate_vectors.py`), relire le diff des fichiers `.expected` (il ne doit montrer que les cas nouveaux).
- **Une nouvelle application de test** : un `.c` dans [`tests/apps/src/`](code:tests/apps/src/) avec la macro `CHECK`, `just build-test-apps`, et un cas dans [`emulator_apps.rs`](code:tests/emulator_apps.rs).
- **Une référence qui change** : `just update-golden <dossier>` (images liées et écrans), ou `INSTA_UPDATE=always cargo test --test <nom>` (transcriptions) ; puis **vérifier** que la différence est celle voulue.
- **Avant de proposer un changement** : `just ci` ; avant de fusionner, `just check-all`.
