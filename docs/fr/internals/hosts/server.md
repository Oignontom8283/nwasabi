---
title: "Le serveur"
description: "Le serveur nwasabi : site embarqué dans le binaire, routes /__nwasabi/, fichiers relus à chaque requête, dossier des sources, émulation dans le serveur avec --gdb et garde-fous."
---

# Le serveur

`src/server/` (binaire `nwasabi`, fonctionnalité `serve`) est un petit serveur **axum**. D'ordinaire, l'émulation s'exécute dans le navigateur, pas dans le binaire : il **sert la page** et fait le lien avec le disque et le réseau. Avec `--gdb`, il fait tourner l'émulation lui-même et la page l'affiche ([plus bas](#l-emulation-dans-le-serveur)).

## Un seul binaire

`build.rs` construit le site web en trois étapes dans `OUT_DIR` (jamais dans l'arbre source) : (1) s'assurer que la cible `wasm32-unknown-unknown` est installée (`rustup target add`), (2) compiler le module WebAssembly avec un `cargo` imbriqué, (3) construire avec Node
(`npm ci`, `@nwasabi/js`, puis l'interface Vue). `rust-embed` (dossier `NWASABI_WEB_DIST`) embarque le résultat dans le binaire. `NWASABI_NO_WEB=1` saute tout cela : le serveur n'a alors qu'une page qui explique comment construire l'interface.
`NWASABI_WEB_DIR=dossier` saute aussi ces étapes, mais embarque un site **déjà construit** (par exemple `web/dist` après
`just build-emulator`) : les binaires des releases sont compilés ainsi pour cinq systèmes, avec le même site, sans Node.js
sur chacun.

## Routes

| Route | Rôle |
|---|---|
| `/` et les fichiers du site | la page, depuis le binaire |
| `/__nwasabi/health` | vérification de vie |
| `/__nwasabi/preload` | l'application `--nwa` (que la page charge au démarrage) |
| `/__nwasabi/version` | **empreintes** des fichiers donnés (`nwa`, `data`, `nmk`, `nfs`, `flash`, `nds`) : la page les interroge pour **recharger** quand un fichier change |
| `/__nwasabi/nmk`, `nfs`, `flash`, `nds` | les fichiers `--nmk`, `--nfs`, `--flash`, `--nds`, tels quels (404 sans eux) |
| `/__nwasabi/source?name=…` | texte d'un fichier source de `--src` |
| `/__nwasabi/emulation` | où tourne l'émulation (`server`) et si `--auto-reload` est donné (`autoReload`) |
| `/__nwasabi/remote` | avec `--gdb` : la WebSocket par laquelle la page affiche l'appareil du serveur |
| `/__nwasabi/gdb`, `/gdb/accept` | l'état du serveur GDB ; la page accepte un débogueur ou non ([GDB](../debugging/gdb.md#l-appareil-que-fait-tourner-le-serveur)) |
| `/__nwasabi/elf/wait` | répond quand l'appareil fait tourner l'application du disque et que son ELF est écrit (`--elf-out`) |

## Le rechargement automatique

Le serveur ne pousse rien : c'est la **page** qui demande si les fichiers ont changé.

```mermaid
sequenceDiagram
  participant D as Développeur
  participant S as Serveur nwasabi
  participant P as Page web
  D->>D: recompile jeu.nwa
  loop une fois par seconde
    P->>S: GET /__nwasabi/version
    S-->>P: empreintes { nwa, data, nmk, nfs, flash, nds }
  end
  Note over P: l'empreinte de « nwa » a changé
  P->>S: GET /__nwasabi/preload
  S-->>P: le nouveau .nwa (relu sur le disque)
  P->>P: charge l'application
```

## L'émulation dans le serveur

Avec `--gdb`, le serveur fait tourner l'appareil lui-même (`player.rs`) : c'est une copie fidèle de la boucle du lecteur de la page (`packages/js/src/player.ts`) et de son Worker, mêmes noms de champs compris. Un fil la cadence à 60 images par seconde ; la page ne lance pas son Worker (`/__nwasabi/emulation` le lui dit) et se connecte à `/__nwasabi/remote` (`remote.rs`, `web/src/remoteEmulation.ts`) avec **les mêmes messages** qu'à son Worker :

```mermaid
sequenceDiagram
  participant P as Page web
  participant S as Serveur (lecteur)
  P->>S: { id, op: "player", method: "key", args: ["ok", true] }
  S->>S: exécute sur l'appareil
  S-->>P: { id, result, state } (la réponse, avec l'état changé)
  loop à chaque image
    S-->>P: l'écran (binaire, 320 × 240 en RGB565) s'il a changé
    S-->>P: { state } : les champs qui ont changé
  end
```

- les octets (application, données) passent en base64 (`{"$bytes": …}`) ;
- les compteurs qui changent à chaque image (images, instructions, temps) sont envoyés au plus dix fois par seconde, comme le fait le Worker ;
- plusieurs pages peuvent être ouvertes : elles montrent **le même appareil** ; une page trop lente pour suivre reçoit à nouveau tout l'état ;
- le serveur charge lui-même `--nwa` (avec `--data` et `--flash`), puis `--nds` et `--nfs`, dans l'ordre de la page : une page qui s'ouvre ne recharge rien ;
- avec `--auto-reload`, un fil surveille l'empreinte de l'application (`--nwa`, `--data`, `--flash`) et recharge l'appareil quand elle change ; avec `--elf-out`, l'ELF de l'appareil est écrit à chaque **génération** (un nouvel appareil), d'un seul coup (fichier temporaire, puis renommage) et seulement s'il change ;
- la capture d'écran et le GIF sont faits dans la page, à partir des images reçues.

## Garde-fous

- **Aucun chemin de requête n'est jamais lu.** Les seuls fichiers lus sont ceux donnés au démarrage, **relus à chaque requête** pour que la page puisse les recharger ; les sources de `--src` sont choisies par la **fin de leur chemin** parmi la liste des fichiers du dossier
  (`source_files`) : le plus long accord gagne, sinon le même nom de fichier.
- Les fichiers `.nmk`, `.nfs`, `.nfd`, `.nds` sont **vérifiés au démarrage** : une erreur de format empêche de démarrer, avec l'endroit de l'erreur.
- Le port GDB n'écoute que sur `--host` (la machine seule par défaut). `--gdb-accept` est refusé si `--host` n'est pas une adresse de la machine seule. `--gdb-headless` valide le `.nwa` avant d'écouter.
- Le modèle (`--model`) et le micrologiciel (`--firmware`) sont passés à chaque session GDB sans page.

## Options

Voir [Le serveur](../../guide/server.md) (guide) : `--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`, `--src`, `--model`, `--firmware`, `--host`, `--port`, `--gdb`, `--gdb-headless`, `--gdb-accept`, `--auto-reload`, `--elf-out`.

## Dans le code

| Où | Quoi |
|---|---|
| [`main.rs`](code:src/server/main.rs) | les options, les routes, les fichiers |
| [`player.rs`](code:src/server/player.rs) | avec `--gdb` : le lecteur, la boucle de la page faite par le serveur ([`Player`](code:src/server/player.rs#Player)) |
| [`remote.rs`](code:src/server/remote.rs) | la WebSocket des pages ([`Remote`](code:src/server/remote.rs#Remote)), le serveur GDB sur l'appareil ([`serve_gdb`](code:src/server/remote.rs#serve_gdb)), [`write_atomic`](code:src/server/remote.rs#write_atomic) |
| [`load_remote`](code:src/server/main.rs#load_remote), [`watch_app`](code:src/server/main.rs#watch_app), [`elf_wait`](code:src/server/main.rs#elf_wait) | le chargement au démarrage, `--auto-reload`, l'attente de l'ELF |
| [`Options`](code:src/server/main.rs#Options) | les options de la ligne de commande |
| [`Served`](code:src/server/main.rs#Served) | ce que le serveur sait servir |
| [`preload`](code:src/server/main.rs#preload), [`version`](code:src/server/main.rs#version), [`stamp`](code:src/server/main.rs#stamp) | le chargement et l'empreinte |
| [`source`](code:src/server/main.rs#source), [`source_files`](code:src/server/main.rs#source_files) | les sources de `--src` |
| [`gdb_status`](code:src/server/main.rs#gdb_status), [`gdb_accept`](code:src/server/main.rs#gdb_accept) | l'état du serveur GDB, l'acceptation par la page |
| [`gdb_session`](code:src/server/main.rs#gdb_session), [`serve_gdb`](code:src/server/main.rs#serve_gdb) | `--gdb-headless` |
| [`build.rs`](code:build.rs) | construction du site embarqué |
| [`server.rs`](code:tests/server.rs) | les tests |

## Pourquoi relire les fichiers à chaque requête

Le serveur sert un **fichier que vous recompilez** : le lire une fois au démarrage obligerait à le relancer. L'empreinte (`stamp`) rend le rechargement bon marché : la page ne rechargera que ce qui a changé. Aucun chemin de la requête n'étant jamais lu, on ne peut pas faire sortir un fichier d'ailleurs que de ceux qui ont été donnés au démarrage.

## Pour modifier

- **Servir un fichier de plus** : un champ de [`Served`](code:src/server/main.rs#Served), une option, une route, et son empreinte dans [`version`](code:src/server/main.rs#version) ; le valider **au démarrage** (une erreur de format ne doit pas attendre la première requête).
- **Une nouvelle route** : toujours sous `/__nwasabi/` pour ne jamais entrer en conflit avec la page.
- **Sécurité** : toute route qui prend un nom (comme `source`) doit le **comparer à une liste** de ce que le serveur connaît, jamais l'ouvrir.
