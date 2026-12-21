---
title: "Déboguer un projet en C, C++ ou Rust"
description: "Compiler une application NumWorks avec ses informations de débogage, l'intégrer à un projet (just, Make, Cargo), la déboguer avec GDB ou un IDE, et évaluer des expressions en C, C++ et Rust."
---

# Déboguer un projet en C, C++ ou Rust

Cette page est celle du développeur d'une application : comment compiler pour qu'on puisse la déboguer ligne par ligne, comment
brancher cela à son projet et à son éditeur, et ce qui change d'un langage à l'autre. Ce que sait faire l'émulateur lui-même (points
d'arrêt, observation, pile, historique) est décrit dans [Déboguer dans l'émulateur](./debug-in-emulator.md) ; ce qui est pris en
charge, et ce qui ne l'est pas, dans [Technologies prises en charge](../reference/technologies.md).

Dans tous les cas, le principe est le même : le compilateur écrit des **informations de débogage DWARF** dans le fichier objet, `nwlink`
les conserve dans le `.nwa`, et Nwasabi les lit au chargement. Elles ne sont pas dans l'image flashée sur la calculatrice : elles n'ajoutent
rien à la taille de l'application installée. Les outils qui lisent ces informations (GDB, la vue Source, la console) ne dépendent pas du
langage ; ceux qui lisent seulement vos sources (l'analyse de code d'un éditeur, `rust-analyzer`) n'ont pas besoin de Nwasabi.

## Compiler

### C

```sh
CFLAGS="$(nwlink eadk-cflags-device) -O0 -g -ffreestanding -fdebug-prefix-map=$(pwd)=."
arm-none-eabi-gcc $CFLAGS -c main.c -o main.o
arm-none-eabi-gcc $CFLAGS $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

`-O0` garde chaque variable en mémoire et chaque ligne à sa place ; `-g` écrit les informations de débogage ;
`-fdebug-prefix-map` remplace le dossier de compilation dans les chemins des sources (le fichier n'a plus le chemin de votre machine).

### C++

Les options sont celles du C, avec ce que le C++ demande de plus quand il n'y a ni système ni bibliothèque standard :

```sh
arm-none-eabi-g++ $CFLAGS -fno-exceptions -fno-rtti -fno-threadsafe-statics -c main.cpp -o main.o
arm-none-eabi-g++ $CFLAGS $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

- pas d'**exceptions** ni de **RTTI** : il n'y a pas de dérouleur de pile pour les exceptions ;
- une classe qui a une fonction virtuelle pure demande `extern "C" void __cxa_pure_virtual() { for (;;) {} }` ;
- un destructeur virtuel demande les opérateurs `operator delete(void *)` et `operator delete(void *, unsigned int)` (vides, s'il n'y a pas
  de tas) ;
- les **constructeurs d'objets globaux ne sont pas exécutés** : construisez vos objets dans `main`.

### Rust

Une application Rust est un programme `no_std` et `no_main` dont `main` est une fonction C :

```rust
#![no_std]
#![no_main]

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }

#[unsafe(link_section = ".rodata.eadk_app_name")] #[used] #[unsafe(no_mangle)]
pub static eadk_app_name: [u8; 4] = *b"Jeu\0";
#[unsafe(link_section = ".rodata.eadk_api_level")] #[used] #[unsafe(no_mangle)]
pub static eadk_api_level: u32 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 { 0 }
```

On compile en fichier objet, puis on le lie comme une application en C :

```sh
rustc --edition 2024 --target thumbv7em-none-eabihf -C panic=abort -C opt-level=0 -C debuginfo=2 \
  -C target-cpu=cortex-m7 -C relocation-model=static --remap-path-prefix "$(pwd)=." --emit=obj -o main.o main.rs
arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib main.o icon.o -o app.nwa
```

### Rust avec Cargo

Un projet Cargo produit une bibliothèque statique que l'on lie comme un fichier objet. `Cargo.toml` :

```toml
[package]
name = "jeu"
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

`.cargo/config.toml` (la cible vaut pour `cargo build`, `cargo check` et pour `rust-analyzer`) :

```toml
[build]
target = "thumbv7em-none-eabihf"
rustflags = ["-C", "target-cpu=cortex-m7", "-C", "relocation-model=static", "--remap-path-prefix=/chemin/du/projet=."]
```

Le code est celui de `main.rs` ci-dessus, placé tel quel dans `src/lib.rs`. La liaison reprend la ligne de
l'application en C, avec la bibliothèque en entier (`--whole-archive`, sinon l'éditeur de liens ne garde que ce qu'il croit utilisé) :

```sh
arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib \
  -Wl,--whole-archive target/thumbv7em-none-eabihf/debug/libjeu.a -Wl,--no-whole-archive icon.o -o jeu.nwa
```

### La bibliothèque `core` et les paniques

La bibliothèque `core` appelle des fonctions de panique pour les contrôles de bornes et de dépassement : si votre projet ne les embarque pas,
l'édition de liens échoue sur `core::panicking::…`. Coupez ces contrôles (`-C overflow-checks=off`, `get_unchecked` à la place de l'indexation) ou
fournissez-les.

## Intégrer au projet

Une recette (`just`, `make`, un script de compilation) qui compile et lie avec `-g`, plus le serveur de Nwasabi qui recharge le
`.nwa` à chaque changement, donne une boucle courte : on enregistre, on recompile, la page se met à jour avec les mêmes points d'arrêt.

```make
# Makefile
jeu.nwa: main.o icon.o
	arm-none-eabi-gcc $(CFLAGS) $(LDFLAGS) -nostdlib $^ -o $@

debug: jeu.nwa
	nwasabi --nwa jeu.nwa --src . --gdb 3333

elf: jeu.nwa
	nwasabi-cli link jeu.nwa --elf jeu.elf
```

```just
# justfile
build:
    cargo build
    arm-none-eabi-gcc $(nwlink eadk-cflags-device) $(nwlink eadk-ldflags-device) -nostdlib \
      -Wl,--whole-archive target/thumbv7em-none-eabihf/debug/libjeu.a -Wl,--no-whole-archive icon.o -o jeu.nwa

debug: build
    nwasabi --nwa jeu.nwa --src . --gdb 3333
```

Deux points sont à surveiller :

- les **adresses** de l'ELF exporté dépendent du modèle de calculatrice et du micrologiciel de la page : générez-le avec le même `--model` et le
  même `--firmware`, ou laissez le serveur l'écrire (`--elf-out`, avec `--gdb`), toujours pour l'appareil qu'il fait tourner ;
- les **chemins** des sources dans les informations de débogage sont ceux de la machine qui a compilé. `--fdebug-prefix-map` (C et C++) et
  `--remap-path-prefix` (Rust) les ramènent au dossier du projet ; le serveur retrouve ensuite les fichiers par la fin de leur chemin.

## Voir ce qu'on débogue

```sh
nwasabi --nwa app.nwa --src .
```

Ouvrez l'onglet **Débogage**, puis la vue **Source**. Le texte des fichiers n'est pas dans le `.nwa` : `--src` indique le dossier où le serveur les
lit (sans lui, glissez les fichiers dans la vue). Posez un point d'arrêt en cliquant à gauche d'une ligne, ou dans la console : `break main`,
`break fichier.c:42`.

## GDB

Le serveur `nwasabi` peut offrir un **serveur GDB** : un débogueur (GDB, ou un éditeur qui le pilote) s'y branche comme à une sonde de
débogage, et pilote **l'émulation que montre la page** : ce que fait GDB (pas, points d'arrêt, mémoire) se voit dans la page, et inversement.

```sh
nwasabi --nwa jeu.nwa --gdb 3333
```

Ce n'est **pas activé par défaut**, ni côté serveur ni côté page : la page doit accepter explicitement un débogueur (case
« Accepter un débogueur GDB » de la vue GDB, décochée à chaque ouverture), ou le serveur être lancé avec `--gdb-accept`. Tant que ce
n'est pas le cas, une connexion est refusée. Avec `--gdb`, c'est le serveur qui fait tourner l'émulation : le débogueur s'y branche
directement, et la page l'affiche.

Pour que GDB connaisse les **fonctions, les lignes et les variables**, donnez-lui l'application liée au format ELF : le serveur l'écrit
avec `--elf-out jeu.elf`, toujours pour l'appareil qu'il fait tourner (modèle et micrologiciel compris). Sans cette option : le bouton
« Télécharger l'ELF » de la vue GDB, ou `nwasabi-cli link jeu.nwa --elf jeu.elf` avec le même `--model` et le même `--firmware`
que la page, car les adresses en dépendent :

```
(gdb) file jeu.elf
(gdb) target remote 127.0.0.1:3333
(gdb) break main
(gdb) list
(gdb) continue
(gdb) x/8xw $sp
(gdb) stepi
(gdb) reverse-stepi
```

Ce qui est pris en charge : lecture et écriture des registres et de la mémoire, points d'arrêt, points d'observation (`watch`,
`rwatch`, `awatch`), pas à pas, reprise, interruption (Ctrl+C), et le **débogage en remontant le temps** (`reverse-stepi`,
`reverse-continue`, grâce à l'historique, démarré à la connexion).

À savoir :

- un seul débogueur à la fois ;
- recharger l'application (ou changer de modèle) termine la session en cours : GDB apprend que le programme est terminé, et la session
  suivante repart avec le nouvel ELF (voir [Quand l'application est rechargée](./server.md#quand-l-application-est-rechargee)) ;
- le serveur n'écoute que sur cette machine (`--host` change l'adresse) : n'ouvrez pas ce port à un réseau auquel vous ne faites pas
  confiance, car un débogueur peut modifier la mémoire et les registres ;
- pour un débogueur sans page ouverte, `--gdb-headless 3333` (avec `--nwa`) lance une émulation à part, qui charge l'application
  telle qu'elle est sur le disque et repart de zéro à chaque connexion ;
- avec `--gdb`, l'application tourne déjà quand le débogueur se connecte : `monitor reset` la relance depuis son point d'entrée et la
  garde en pause, pour que les points d'arrêt posés ensuite ne soient pas manqués (GDB garde ses registres en cache :
  `maintenance flush register-cache` les lui fait relire) ;
- le protocole est le Remote Serial Protocol de GDB, avec description XML des registres du Cortex-M, mode sans acquittement, `vCont`, points d'arrêt logiciels et matériels, `ReverseStep` et `ReverseContinue` ;
- sans `file jeu.elf`, GDB ne connaît que les adresses et le désassemblage ; avec lui (et une application compilée avec `-g`), `list`,
  `info locals`, `print`, `next`, `finish`, `backtrace` et les points d'arrêt sur une ligne fonctionnent comme sur n'importe quelle cible.

## Les éditeurs et les IDE

Ce que parle Nwasabi, c'est le protocole de GDB (voir [GDB](#gdb)). Tout éditeur qui sait piloter GDB sur une cible distante peut donc s'y
brancher, sans extension propre à Nwasabi : le serveur (`--gdb 3333`) joue le rôle de la sonde de débogage, et l'application liée au format
ELF (`--elf-out jeu.elf`) celui du programme à déboguer. Le débogueur doit être accepté (case de la vue GDB, ou `--gdb-accept`), ou le
serveur être lancé avec `--gdb-headless 3333`, qui n'a pas besoin de page.

Pour qu'une seule touche (F5) enchaîne tout, lancez le serveur une fois :

```sh
nwasabi --nwa jeu.nwa --src . --gdb 3333 --gdb-accept --auto-reload --elf-out jeu.elf --open
```

À chaque lancement du débogage, l'éditeur recompile l'application ; le serveur voit le nouveau `.nwa`, le recharge et écrit le nouvel ELF ;
la tâche attend que ce soit fait (`/__nwasabi/elf/wait`), puis GDB se branche avec les bons symboles.

### Visual Studio Code

Avec l'extension C/C++ de Microsoft, un `.vscode/launch.json` qui se branche sur le serveur :

```json
{
  "version": "0.2.0",
  "configurations": [
    {
      "name": "Nwasabi",
      "type": "cppdbg",
      "request": "launch",
      "program": "${workspaceFolder}/jeu.elf",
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

`"program"` est le fichier de `--elf-out`. Les deux commandes de `postRemoteConnectCommands` relancent l'application depuis son début, en
pause, avant que l'éditeur pose ses points d'arrêt et la laisse continuer. La tâche `build` d'un `.vscode/tasks.json` compile, puis attend que le serveur ait rechargé
l'application et écrit son ELF :

```json
{
  "version": "2.0.0",
  "tasks": [
    {
      "label": "build",
      "type": "shell",
      "command": "make jeu.nwa && curl -sf 'http://127.0.0.1:8080/__nwasabi/elf/wait?timeout=10000'"
    }
  ]
}
```

L'extension *Native Debug* (`"type": "gdb"`, `"request": "attach"`, `"target": "127.0.0.1:3333"`, `"remote": true`) et *Cortex-Debug* (serveur « external »,
`gdbTarget` à `127.0.0.1:3333`) se règlent de la même façon. Pour du Rust, ces configurations conviennent aussi : le débogueur est GDB, qui lit
le DWARF de `rustc`. L'option `CodeLLDB` (LLDB) parle aussi le protocole distant (`gdb-remote`), mais Nwasabi n'a été vérifié qu'avec GDB.

### CLion, Eclipse, Zed, Neovim

Même principe : une cible GDB distante (« Remote Debug », « GDB Hardware Debugging », `target remote`), le programme `jeu.elf`, l'adresse `127.0.0.1:3333`.
Avec Neovim, `nvim-dap` appelle `gdb --interpreter=dap` (GDB 14 et suivants).

### rust-analyzer

`rust-analyzer` est un serveur de langage : il analyse le code (complétion, erreurs, types) sans exécuter ni déboguer quoi que ce soit, et n'a pas besoin de
Nwasabi. Il lit le `Cargo.toml` et le `.cargo/config.toml` du projet : avec la cible `thumbv7em-none-eabihf` fixée comme ci-dessus, il analyse le
code pour la bonne architecture, avec `core` sans `std`. Un projet `no_std` n'a pas de tests à lancer : désactivez les lentilles « Run » et
« Debug » de l'éditeur (`"rust-analyzer.lens.run.enable": false`) et lancez le débogage par la configuration ci-dessus. Pour qu'il
ne cherche pas de tests dans une bibliothèque `no_std`, mettez `test = false` dans la section `[lib]`.

Même séparation pour `clangd` en C et C++ : il lit un `compile_commands.json` (par exemple produit par `bear -- make`) et n'a pas besoin du débogueur.

## Les expressions

La console (`print`), la zone « Expressions suivies » de la vue Source et la commande `eval` du protocole évaluent des expressions avec la
syntaxe du C, quel que soit le langage du programme :

| Ce que l'on écrit | Exemples |
|---|---|
| variables, champs, tableaux, pointeurs | `total`, `shape->corner.x`, `grid[1][2]`, `*p`, `&n`, `p[3]` |
| arithmétique, comparaisons, bits, logique | `a + b * 2`, `n % 4 == 0`, `x & 0xff`, `x << 2 \| 1`, `a && !b` |
| flottants | `ratio * 2`, `-wide`, `1.5e2`, `(int)(ratio * 3)` |
| conversions et tailles | `(char)n`, `(unsigned char)-1`, `(Point *)p`, `*(int *)0x20000000`, `sizeof(Item)`, `sizeof grid` |
| conditions et virgule | `n > 2 ? a : b`, `(x = 1, x + 1)` |
| affectations et incréments | `x = 5`, `total += 2`, `i++`, `--count`, `words[1] = 99`, `$r0 = 7` |
| appels de fonctions | `fib(6)`, `add(2, 3)`, `op(3, 4)` par un pointeur de fonction |
| registres | `$r0` … `$r12`, `$sp`, `$lr`, `$pc` |
| caractères | `'A'`, `'\n'`, `'\x41'` |

Une affectation ou un appel **modifient l'appareil** : l'application reprend ensuite avec ces valeurs, et l'historique pour
[remonter le temps](./debug-in-emulator.md#remonter-le-temps) repart de là. Un appel exécute la fonction sur l'appareil (au plus 50 millions
d'instructions) puis rétablit le processeur : les registres et la pile sont ceux d'avant, la mémoire garde les effets de la fonction. Les
points d'arrêt posés dans la fonction appelée n'interrompent pas l'appel.

Les types se nomment comme dans le programme : `int`, `unsigned char`, `Point`, `struct Item`, `Kind`, `uint8_t`, avec `*` pour un pointeur.

## En C++

Les noms s'écrivent comme dans le code : `shapes::Rect`, `Stack<int, 4>`, `shapes::Shape::counter`. Les noms de fonctions sont lisibles
(`Stack<int, 4>::push`, et non `_ZN5StackIiLi4EE4pushERKi`) et `break` accepte le nom complet ou sa fin : `break Rect::grow`.

```
rect                        {<Shape> = {_vptr.Shape = 0x9057098c, name_ = 0x90570960 "rect", color_ = Green, id_ = 1}, origin_ = {x = 1, y = 2}, width_ = 3, height_ = 4}
rect.area()                 12                              (méthode virtuelle, par la table des fonctions virtuelles)
list[1]->area()             25                              (un pointeur de classe de base : la méthode de la classe réelle)
rect.grow(2)                <void>
(shapes::Rect *)list[0]     0x2003efa0
shapes::Shape::counter      2                               (membre statique)
combine(1, 2)               3     combine(1, 2, 3)  6     combine(1.5f, 2.0f)  3.0    (surcharges)
size_                       0                               (dans une fonction membre : this->size_)
```

- une **classe de base** s'affiche comme un champ `<Shape>` ; ses champs se lisent directement (`rect.id_`) ;
- une **référence** (`int &`) se lit comme l'objet qu'elle désigne ;
- une **énumération fortement typée** (`enum class`) s'affiche par le nom de ses valeurs ;
- une fonction membre **définie dans la classe et jamais appelée** n'est pas compilée : l'appeler donne « la méthode n'existe pas dans le programme ».

## En Rust

```
*self                       Circle {center = {x = 1, y = 2}, radius = 2}      (une énumération : la variante active et ses champs)
shapes                      {Circle {…}, Rect {corner = {x = 0, y = 0}, width = 3, height = 4}, Empty}
counter                     {count = 5, step = 5}
counter.advance()           5                                (une méthode : Type::méthode sur l'objet)
self.count                  0                                (self est une référence : elle est traversée)
main::GLOBAL_TOTAL          0                                (une variable globale, par son nom complet ou son nom seul)
factorial(5)                120
items                       {data_ptr = 0x2003efb0, length = 4}   (une tranche : son pointeur et sa longueur)
```

Les fonctions s'appellent par leur nom complet (`main::Counter::advance`) ; `break` accepte aussi le nom seul (`break advance`). Une
méthode d'un trait (`<main::Shape as main::Area>::area`) s'appelle sur l'objet : `shape.area()`.

## Ce qui ne marche pas (encore)

- un appel de fonction dont **le résultat est une structure ou un tableau** (une valeur Rust comme `Option<u32>`, un objet C++ rendu par valeur) :
  la fonction est exécutée, mais le résultat n'est pas affiché ;
- les **arguments structures** d'un appel, et au-delà de seize flottants ;
- les **chaînes de caractères littérales** dans une expression (`"texte"`) : elles n'ont pas d'adresse dans l'application ;
- en C++, les **fonctions membres en ligne jamais utilisées**, et les modèles que le programme n'a pas instanciés ;
- le code compilé avec `-O2` : variables optimisées (`<optimized out>`), fonctions en ligne sans cadre propre, lignes qui sautent.
