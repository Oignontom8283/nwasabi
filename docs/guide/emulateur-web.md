---
title: "L'émulateur web"
description: "Utiliser l'émulateur de Nwasabi dans le navigateur : ouvrir une application, paramètres d'adresse, fichiers pris en charge, touches, vitesse, captures et GIF."
---

# L'émulateur web

L'émulateur est dans le navigateur, à l'adresse `/emulator/` du site, ou servi par `nwasabi` (le serveur local).

## Charger des fichiers

L'extension d'un fichier fourni à la page décide de ce qui est chargé :

| Extension | Contenu | Format |
|---|---|---|
| `.nwa` | l'application | — |
| `.nmk` | les touches (clavier et gestes) | [`nmk`](../reference/formats/nmk.md) |
| `.nfs` | les fichiers de la calculatrice | [`nfs`](../reference/formats/nfs.md) |
| `.nfd` | des [données auxiliaires en flash](../reference/donnees-flash.md) ; l'application est relancée | [`nfd`](../reference/formats/nfd.md) |
| `.nds` | un état d'émulation à reprendre | [`nds`](../reference/formats/nds.md) |

## Paramètres de l'adresse

Tout peut être donné dans l'adresse. Les adresses de fichiers sont absolues ou relatives à la page ; un autre site
doit autoriser leur lecture (CORS).

| Paramètre | Rôle |
|---|---|
| `nwa=` | application à lancer |
| `data=` | données externes de l'application |
| `nmk=` | mapping des touches |
| `nfs=` | fichiers de la calculatrice |
| `flash=` | données auxiliaires en flash de l'application |
| `model=` | modèle émulé : `n0110`, `n0115` ou `n0120` |
| `firmware=` | disposition du firmware : `24` (appareils relevés, par défaut) ou `26.4.0` (voir [Modèles et mémoire](../reference/modeles-memoire.md)) |
| `nds=` | état à reprendre (il contient son application : il remplace `nwa=`) |
| `lang=` | langue de l'interface : `fr` ou `en` (sinon le dernier choix, puis la langue du navigateur) |

Exemple : `…/emulator/?nwa=https://exemple.org/jeu.nwa&nmk=https://exemple.org/jeu.nmk&lang=fr`.

Sans préfixe, une valeur est une adresse. Deux préfixes permettent de donner le contenu lui-même, ou de le dire
explicitement :

| Valeur | Sens | Paramètres |
|---|---|---|
| `link:https://exemple.org/jeu.nwa` | une adresse (même effet que sans préfixe) | tous |
| `base64:f0VMRgEBAQ…` | les octets eux-mêmes, en base64 | tous (pour un format JSON : le document encodé en UTF-8) |
| `{…}` | le document JSON lui-même | `nmk=`, `nfs=`, `flash=`, `nds=` |

Le préfixe `base64:` est nécessaire, car un texte comme `jeu` est à la fois une adresse relative et du base64 valide.
La variante « URL » de base64 (`-` et `_` à la place de `+` et `/`, sans `=` à la fin) est acceptée et n'a rien à
encoder dans une adresse ; avec la variante habituelle, un `+` laissé tel quel arrive en espace, et il est rendu.

Un document JSON écrit tel quel doit être encodé pour une URL (`encodeURIComponent` en JavaScript) : sans cela, un
`&`, un `#` ou un `+` dans le document serait mal lu. Exemple :
`…/emulator/?nwa=jeu.nwa&nmk=%7B%22nmk%22%3A1%2C%22keyboard%22%3A%7B%22Space%22%3A%22ok%22%7D%7D` (le mapping
`{"nmk":1,"keyboard":{"Space":"ok"}}`).

Une adresse trop longue peut être refusée par certains serveurs ou navigateurs ; pour un gros contenu (une
application, un état `.nds`), un fichier reste préférable.

Dans un document JSON (donné par une adresse, écrit dans l'URL ou ouvert depuis l'ordinateur), un contenu binaire
peut être un lien `"link:…"` vers un fichier plutôt que des octets en base64 (voir
[Formats de fichiers](../reference/formats/index.md#contenus-binaires-et-liens)). Un lien relatif se lit par rapport
à l'adresse du document, ou par rapport à la page pour un document écrit dans l'URL ou ouvert depuis l'ordinateur.

Avec le serveur : `nwasabi --nwa jeu.nwa --nmk jeu.nmk --nfs fichiers.nfs --flash morceaux.nfd --nds etat.nds`.

### Fichiers du serveur qui changent

Le serveur relit ses fichiers (`--nwa`, `--data`, `--nmk`, `--nfs`, `--flash`, `--nds`) à chaque requête et donne leur empreinte sur
`/__nwasabi/version`. La page la compare une fois par seconde : quand un fichier change sur le disque, la page propose de recharger (raccourci **Ctrl + R**). Un réglage (désactivé par défaut) permet de les recharger sans rien demander. Un fichier devenu invalide n'arrête pas le
serveur : la page affiche l'erreur.

## Texte propre à votre installation

Si vous compilez le site vous-même, vous pouvez y ajouter une fenêtre d'informations sans toucher aux
fichiers du dépôt, avec des variables d'environnement lues à la compilation :

| Variable | Rôle |
|---|---|
| `NWASABI_INFO` | le texte, en Markdown simple (gras, italique, liens, listes ; pas de tableaux ni de HTML) |
| `NWASABI_INFO_FILE` | ou le chemin d'un fichier Markdown |
| `NWASABI_INFO_TITLE` | le titre de la fenêtre (par défaut « Informations ») |

Exemple : `NWASABI_INFO_FILE=infos.md cargo build --release --features serve`. Sans texte, la fenêtre n'existe pas.
