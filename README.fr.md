<div align="center">

<img src="assets/logo/logo-bordered.svg" alt="Logo de Nwasabi" width="128" height="128">

# Nwasabi

**Émulateur NumWorks pour applications `.nwa`.**

[![crates.io](https://img.shields.io/crates/v/nwasabi?logo=rust&color=74AD3A)](https://crates.io/crates/nwasabi)
[![npm](https://img.shields.io/npm/v/%40nwasabi%2Fjs?logo=npm&label=%40nwasabi%2Fjs&color=74AD3A)](https://www.npmjs.com/package/@nwasabi/js)
[![Documentation](https://img.shields.io/badge/docs-nwasabi.org-74AD3A)](https://nwasabi.org/fr/)
[![CI](https://github.com/Oignontom8283/nwasabi/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Oignontom8283/nwasabi/actions/workflows/ci.yml)
[![Licence : AGPL-3.0 avec exception](https://img.shields.io/badge/licence-AGPL--3.0%20%2B%20exception-74AD3A)](#licence)

**🇫🇷 FR** · [🇬🇧 EN](README.md)

[**Essayer l'émulateur**](https://nwasabi.org/emulator/?lang=fr) · [**Documentation**](https://nwasabi.org/fr/) · [Releases](https://github.com/Oignontom8283/nwasabi/releases) · [Contribuer](.github/CONTRIBUTING.fr.md)

---

</div>

Nwasabi est un **émulateur** (web et PC) pour les applications externes des calculatrices NumWorks.

Il prend une application au format natif standard `.nwa` et l'exécute en émulant **fidèlement** l'architecture matérielle
et le système d'exploitation de la calculatrice.

Donnez simplement le `.nwa` à la page web, avec si besoin ses fichiers annexes (voir les
[formats de fichiers](https://nwasabi.org/fr/reference/formats/)), et l'application démarre.

## Fonctionnalités

- [x] N'importe quel `.nwa`, tel quel
- [x] Dans le navigateur
- [x] Sur un PC, sans dépendance
- [x] Rechargement automatique quand l'application est recompilée
- [x] Débogage du code source (C, C++, Rust…) : points d'arrêt, variables, pile
- [x] Débogage via **GDB**, y compris en remontant le temps (`reverse-stepi`, `reverse-continue`)
- [x] CLI pour l'automatisation et l'intégration continue : captures d'écran, enregistrement et rejeu
- [x] Sauvegarde et reprise d'une émulation en pause
- [x] Bibliothèques JavaScript et Rust pour intégrer l'émulateur ailleurs, librement

## Techniquement

- Émule un processeur **ARM Cortex-M7** en Thumb-2, avec l'extension DSP et l'unité de calcul flottant **FPv5**, vérifié
  instruction par instruction contre QEMU ([le processeur](https://nwasabi.org/fr/fonctionnement/processeur/),
  [la virgule flottante](https://nwasabi.org/fr/fonctionnement/processeur/virgule-flottante),
  [la vérification](https://nwasabi.org/fr/fonctionnement/verification/)).
- Respecte l'**ABI officielle** de NumWorks : une application appelle les mêmes fonctions du système (écran, clavier,
  temps, fichiers…) que sur la vraie calculatrice ([appels système](https://nwasabi.org/fr/reference/appels-systeme),
  [le noyau simulé](https://nwasabi.org/fr/fonctionnement/noyau/)).
- Émule l'**architecture de la mémoire** de chaque modèle, et pas seulement les fonctions du système : les applications
  qui utilisent des « hacks » fonctionnent normalement ([modèles et mémoire](https://nwasabi.org/fr/reference/modeles-memoire)).
- Lie et place le `.nwa` (un fichier **ELF**) en mémoire comme l'outil officiel : le résultat est identique, octet pour
  octet, à celui de `arm-none-eabi-ld`, à la fusion des chaînes près
  ([édition de liens](https://nwasabi.org/fr/fonctionnement/edition-de-liens/)).
- Lit les informations de débogage **DWARF**, parle le protocole **GDB** (Remote Serial Protocol) et garde un historique
  d'exécution pour remonter le temps ([débogage](https://nwasabi.org/fr/fonctionnement/debogage/)).
- Repose sur un seul cœur en **Rust**, compilé en natif et en **WebAssembly** : une même exécution donne exactement le
  même résultat partout ([les hôtes](https://nwasabi.org/fr/fonctionnement/hotes/)).

Ce qui n'est pas émulé est listé dans [Compatibilité et limites](https://nwasabi.org/fr/reference/compatibilite).

```mermaid
flowchart LR
    nwa[".nwa"] --> core
    subgraph core ["Cœur Rust"]
        cpu["Processeur<br/>Cortex-M7"]
        kernel["Système<br/>simulé"]
    end
    core --> wasm["WebAssembly<br/>@nwasabi/wasm"]
    wasm --> js["@nwasabi/js"]
    js --> web["Émulateur web"]
    web --> server["Serveur nwasabi<br/>(+ GDB)"]
    core --> cli["nwasabi-cli"]
```

## Installer

### Les binaires précompilés

Chaque [release](https://github.com/Oignontom8283/nwasabi/releases) fournit l'ensemble des outils et ressources pour
**Windows** (x86_64, ARM64), **Linux** (x86_64, ARM64, liés statiquement) et **macOS** (x86_64, ARM64), ou en WebAssembly selon l'élément.

Les releases contiennent les fichiers suivants :

| Fichier                                      | Contenu                                                                               |
| -------------------------------------------- | ------------------------------------------------------------------------------------- |
| `nwasabi-<v>-<os>`                           | le serveur, avec l'émulateur web embarqué                                             |
| `nwasabi-cli-<v>-<os>`                       | l'outil en ligne de commande                                                          |
| `nwasabi-<v>.wasm`                           | le cœur compilé en WebAssembly, seul                                                  |
| `nwasabi-emulator-<v>.zip`                   | l'émulateur web, à héberger tel quel sur n'importe quel serveur de fichiers statiques |
| `nwasabi-docs-<v>.zip`                       | le site de documentation complet, avec son émulateur, pour le consulter hors ligne    |
| `nwasabi-js-<v>.tgz`, `nwasabi-wasm-<v>.tgz` | les paquets npm tels qu'ils sont publiés                                              |

Les deux sites (`emulator` et `docs`) doivent être servis par un serveur web, même local : `python3 -m http.server` dans le
dossier décompressé suffit. Ouverts directement depuis le disque, ils ne marchent pas.

> [!NOTE]
> La documentation d'une release est celle **de cette version**. Le site en ligne, lui, est mis à jour dès qu'une page est
> corrigée, sans attendre la release suivante : à un moment donné, les deux peuvent différer.

#### Attestation de provenance

Les binaires ne sont pas signés par un certificat Windows ou Apple : le système peut demander une confirmation au premier
lancement.

Chaque fichier d'une release a en revanche une **attestation de provenance**, qui prouve qu'il sort de l'intégration
continue de ce dépôt sans modification :

```sh
gh attestation verify nwasabi-<version>-linux-x86_64.tar.gz --repo Oignontom8283/nwasabi
```

### Avec Cargo

**Prérequis :**

- Node.js et npm ;
- un accès au réseau ;
- la cible Rust `wasm32-unknown-unknown`.

> [!TIP]
> Installer la cible Rust avec :
>
> ```sh
> rustup target add wasm32-unknown-unknown
> ```

**Installer :**

```sh
cargo install nwasabi                  # le serveur, avec l'émulateur
cargo install nwasabi --features cli   # le serveur et nwasabi-cli
```

Cette compilation construit aussi l'émulateur web : c'est pour cela qu'il faut Node.js et npm.

### Intégration web

```sh
npm install @nwasabi/js @nwasabi/wasm
```

**Depuis JavaScript**, dans une page :

```ts
import { Player } from "@nwasabi/js";
import { wasmUrl } from "@nwasabi/wasm";

const player = await Player.create(await fetch(wasmUrl));
player.attach(document.querySelector("canvas")!);
player.load(new Uint8Array(await file.arrayBuffer()), file.name);
```

## Utilisation

### Émulateur web

Rien à installer : ouvrez [nwasabi.org/emulator](https://nwasabi.org/emulator/?lang=fr) et donnez-lui votre `.nwa`. Une
application peut aussi s'ouvrir directement par l'adresse de la page :

```text
https://nwasabi.org/emulator/?nwa=https://exemple.org/jeu.nwa
```

### Serveur local

Le serveur sert l'émulateur sur votre machine, et recharge la page quand le `.nwa` change sur le disque : pratique pendant le développement.

```sh
nwasabi --nwa jeu.nwa --open
```

### Ligne de commande

`nwasabi-cli` exécute une application sans navigateur, pour les scripts, les tests et l'intégration continue :

```sh
nwasabi-cli run jeu.nwa --frames 300 --press right --screenshot ecran.png --json
```

### GDB (débogage)

Nwasabi propose une intégration du protocole GDB pour déboguer une application en cours d'exécution, en C, C++ ou Rust :

```sh
nwasabi --nwa jeu.nwa --gdb-headless 3333
gdb-multiarch jeu.elf -ex "target remote 127.0.0.1:3333"
```

`jeu.elf` est l'application liée, que donne `nwasabi-cli link jeu.nwa --elf jeu.elf`. Avec `--gdb` au lieu de
`--gdb-headless`, GDB pilote l'émulation de la page ouverte, une fois que celle-ci l'a accepté.

## Documentation

La documentation complète est sur **[nwasabi.org](https://nwasabi.org/fr/)** :

| Pour… | Page |
| --- | --- |
| choisir comment l'utiliser et l'installer | [Premiers pas](https://nwasabi.org/fr/guide/) |
| ouvrir une application dans le navigateur | [L'émulateur web](https://nwasabi.org/fr/guide/emulateur-web) |
| développer avec rechargement automatique | [Le serveur](https://nwasabi.org/fr/guide/serveur) |
| écrire des scripts et des tests | [La ligne de commande](https://nwasabi.org/fr/guide/cli) |
| déboguer en C, C++ ou Rust | [Déboguer le code source](https://nwasabi.org/fr/guide/deboguer-c-cpp-rust), [Déboguer dans l'émulateur](https://nwasabi.org/fr/guide/deboguer-emulateur) |
| intégrer l'émulateur dans un programme | [La bibliothèque JavaScript](https://nwasabi.org/fr/reference/bibliotheque-js), [le protocole de session](https://nwasabi.org/fr/reference/protocole-session) |
| connaître les fichiers de Nwasabi | [Formats de fichiers](https://nwasabi.org/fr/reference/formats/) |
| savoir ce qui est émulé, ou pas | [Compatibilité et limites](https://nwasabi.org/fr/reference/compatibilite) |
| comprendre l'intérieur (processeur, mémoire, système, éditeur de liens) | [Fonctionnement](https://nwasabi.org/fr/fonctionnement/) |

## Compiler depuis les sources

**Prérequis :** Rust (édition 2024, version 1.88 au moins) avec la cible `wasm32-unknown-unknown`, Node.js 22 et
[`just`](https://github.com/casey/just), qui regroupe toutes les commandes du projet.

```sh
just build-server                   # le serveur (embarque l'émulateur)
just build-cli                      # l'outil en ligne de commande
just serve --nwa jeu.nwa            # lance le serveur sur http://127.0.0.1:8080/
just emulator                       # l'émulateur seul
just docs                           # le site de documentation, en local
just ci                             # les vérifications avant de proposer un changement
```

Ce sont les plus utiles : toutes les commandes du projet, avec leur explication, sont dans le [`justfile`](justfile)
(`just --list` les affiche).

## Contribuer

Les contributions sont les bienvenues : signalements de bugs, idées, corrections, documentation. Le
[guide de contribution](.github/CONTRIBUTING.fr.md) explique comment le projet est organisé, comment le tester, et les règles
d'écriture du code, des commits et de la documentation. Les échanges suivent le [code de conduite](.github/CODE_OF_CONDUCT.md) (en anglais, avec un lien vers sa traduction officielle),
et une faille de sécurité se signale comme le décrit la [politique de sécurité](.github/SECURITY.md) (en anglais).

### L'IA dans ce projet

Vu sa nature, le projet utilise l'IA pour son développement, sous des règles d'utilisation strictes, décrites dans le
[guide de contribution](.github/CONTRIBUTING.fr.md#lia-dans-vos-contributions).

## Licence

Nwasabi est sous [GNU Affero General Public License version 3](LICENSE) (AGPL-3.0), avec une permission supplémentaire :
l'[exception de liaison](LINKING-EXCEPTION). En SPDX : `AGPL-3.0-only WITH AdditionRef-nwasabi-linking-exception`.

En résumé :

- Vous pouvez **utiliser Nwasabi comme bibliothèque** et le combiner avec votre propre code, y compris en compilant le tout
  en un seul binaire ou un seul module WebAssembly, tant que votre code ne passe que par son interface publique. Votre code
  peut alors avoir la licence de votre choix.
- Si vous **modifiez le cœur lui-même** (y compris en ajoutant du code qui étend ou change l'émulation), vos modifications
  restent libres sous AGPL-3.0, y compris quand le logiciel est utilisé à travers un réseau.
- Les versions modifiées sont invitées à garder la permission supplémentaire, pour rester utilisables par les autres aux
  mêmes conditions.

En cas de doute, ce sont les textes de [`LICENSE`](LICENSE) et de [`LINKING-EXCEPTION`](LINKING-EXCEPTION) qui font foi.

Certaines parties du dépôt ont une autre licence :

| Partie                                                           | Licence                                                    |
| ---------------------------------------------------------------- | ---------------------------------------------------------- |
| `@nwasabi/wasm`, le cœur compilé en WebAssembly                  | la même que le cœur : AGPL-3.0 avec l'exception de liaison |
| `@nwasabi/js`, la bibliothèque JavaScript (`packages/js/`)       | MIT ou Apache-2.0, au choix                                |
| la police **Nwasabi Pixels** (`tools/font/`, `src/kernel/font/`) | MIT ou Apache-2.0, au choix                                |
| l'icône GitHub (`assets/icons/github.svg`), reprise d'Octicons   | MIT (voir [`assets/README.md`](assets/README.md))          |

> [!NOTE]
> Nwasabi est un projet communautaire et indépendant. Il n'est ni affilié à NumWorks, ni approuvé ou soutenu par NumWorks
> ou par l'un de ses partenaires. Les noms de produits et les marques citées appartiennent à leurs propriétaires respectifs
> et ne servent ici qu'à les désigner.
