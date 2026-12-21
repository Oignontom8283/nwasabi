---
title: "Le serveur local nwasabi"
description: "Lancer le serveur nwasabi : options, rechargement automatique de l'application, dossier des sources, serveur GDB et ELF pour les éditeurs."
---

# Le serveur local `nwasabi`

`nwasabi` sert l'émulateur web depuis votre machine. L'émulation tourne d'ordinaire dans le navigateur : le serveur donne la page, les
fichiers que vous lui indiquez, et sait quand ils changent sur le disque. Avec `--gdb`, c'est le serveur qui fait tourner l'émulation, et la
page l'affiche ([plus bas](#brancher-gdb)).

```sh
nwasabi --nwa jeu.nwa --nmk jeu.nmk --open
```

Il affiche l'adresse à ouvrir (`http://127.0.0.1:8080/` par défaut). Avec les sources du dépôt : `just serve --nwa jeu.nwa`.

## Options

| Option | Rôle |
|---|---|
| `--nwa FICHIER.nwa` | application à charger dans la page |
| `--data FICHIER` | données externes de l'application (ROM, script…) ; demande `--nwa` |
| `--nmk FICHIER.nmk` | mapping des touches ([format](../reference/formats/nmk.md)), vérifié au démarrage |
| `--nfs FICHIER.nfs` | fichiers de la calculatrice à charger ([format](../reference/formats/nfs.md)) |
| `--src DOSSIER` | dossier des sources : la vue Source de la page y lit le texte des fichiers que désignent les informations de débogage (voir [Déboguer le code source](./debug-in-emulator.md#deboguer-le-code-source)) |
| `--flash FICHIER.nfd` | [données auxiliaires en flash](../reference/flash-data.md) de l'application ([format](../reference/formats/nfd.md)), vérifié au démarrage |
| `--nds FICHIER.nds` | état à reprendre ([format](../reference/formats/nds.md)) ; il contient son application |
| `--model n0110\|n0115\|n0120` | modèle émulé (défaut `n0110`) |
| `--firmware 24\|26.4.0` | disposition du firmware (défaut `24`) ; voir [Modèles et mémoire](../reference/models-and-memory.md) |
| `--port N` | port d'écoute (défaut 8080 ; 0 : un port libre) |
| `--host ADRESSE` | adresse d'écoute (défaut `127.0.0.1` : cette machine seulement) |
| `--open` | ouvre la page dans le navigateur |
| `--gdb PORT` | serveur GDB : le serveur fait tourner l'émulation, la page l'affiche ([plus bas](#brancher-gdb)) |
| `--gdb-headless PORT` | serveur GDB sur une émulation sans page |
| `--gdb-accept` | accepte un débogueur dès le départ ; demande `--gdb` et une adresse d'écoute locale |
| `--auto-reload` | recharge l'application dès que son fichier change, quel que soit le réglage de la page |
| `--elf-out FICHIER.elf` | écrit l'ELF de l'application en cours à chaque changement ; demande `--gdb` ou `--gdb-headless` |

Un fichier invalide arrête le serveur au démarrage, avec l'endroit de l'erreur.

## Recompiler sans recharger à la main

Le serveur relit ses fichiers à chaque requête et donne leur empreinte. La page la compare une fois par seconde : quand le `.nwa`
(ou un autre fichier donné) change sur le disque, la page propose de recharger (**Ctrl + R**). Un
réglage, désactivé par défaut, les recharge sans rien demander.

`--auto-reload` impose ce rechargement automatique pour la visite, sans modifier le réglage enregistré. Avec `--gdb`, c'est le
**serveur** qui surveille l'application (`--nwa`, `--data`, `--flash`) et la recharge, même si l'onglet est caché ou qu'aucune page
n'est ouverte.

Cela donne la boucle de travail habituelle : on compile, on regarde, sans toucher à la page.

## Brancher GDB

Avec `--gdb PORT`, le serveur fait tourner l'émulation lui-même et accepte un débogueur (GDB, LLDB, VS Code…) qui la pilote. La
page n'émule plus : elle se connecte au serveur, affiche l'écran qu'il envoie et lui transmet les touches et les commandes. Toutes ses
vues (mémoire, recherche, historique, débogage, fichiers) restent disponibles, et plusieurs pages ouvertes montrent le même appareil.
L'émulation garde son rythme quand l'onglet est caché.

```sh
nwasabi --nwa jeu.nwa --gdb 3333
```

Le serveur charge lui-même l'application et les fichiers donnés (`--flash`, `--nds`, `--nfs`) : une page qui s'ouvre ne relance rien.

C'est une option, et rien n'est actif par défaut : sans `--gdb`, aucun port n'est ouvert pour un débogueur ; avec `--gdb`, le
serveur écoute mais **refuse les débogueurs** tant que vous n'avez pas coché « Accepter un débogueur GDB » dans la vue GDB
de la page (ce réglage n'est pas retenu d'une visite à l'autre), ou lancé le serveur avec `--gdb-accept`. Cette option n'est
acceptée que si le serveur écoute sur cette machine (`--host` à `127.0.0.1`, `::1` ou `localhost`). Puis :

```
(gdb) target remote 127.0.0.1:3333
```

Détails et commandes prises en charge : [GDB](./debug-c-cpp-rust.md#gdb).

Le serveur n'écoute que sur cette machine. N'exposez pas ce port sur un réseau : un débogueur connecté peut lire et écrire toute la
mémoire de l'émulation.

### L'ELF pour le débogueur

GDB lit les fonctions, les lignes et les variables dans l'application liée au format ELF. Avec `--elf-out jeu.elf`, le serveur l'écrit
lui-même, pour l'appareil qu'il fait tourner : au démarrage, puis à chaque rechargement, changement de modèle ou état repris. Le fichier
est écrit d'un seul coup (un fichier temporaire, puis renommé), et seulement si son contenu change.

`GET /__nwasabi/elf/wait` répond quand l'appareil fait tourner l'application telle qu'elle est sur le disque et que son ELF est écrit
(`?timeout=` en millisecondes, 10 000 par défaut ; code 504 au-delà, 409 sans `--gdb` et `--auto-reload`). Une tâche de compilation
l'appelle avant de lancer le débogueur, pour que GDB ne lise jamais l'ancien ELF.

### Quand l'application est rechargée

Recharger l'application, changer de modèle ou reprendre un état crée un appareil neuf : le code n'est plus aux mêmes adresses. La session
GDB en cours apprend alors que **le programme est terminé**, à sa commande suivante (aussitôt si elle était en train de l'exécuter). Ce
n'est pas une erreur : ses symboles et ses points d'arrêt sont ceux de l'ancien code, et la session suivante repart avec le nouvel ELF.
Le serveur n'a pas besoin d'être relancé.


## Texte propre à votre installation

Si vous compilez le site vous-même, une fenêtre « i » (à côté de « Relancer ») peut porter votre texte, avec des variables
d'environnement lues à la compilation (`NWASABI_INFO`, `NWASABI_INFO_FILE`, `NWASABI_INFO_TITLE`) : voir [L'émulateur web](./web-emulator.md).
