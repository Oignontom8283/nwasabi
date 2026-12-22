**🇫🇷 FR** · [🇬🇧 EN](CONTRIBUTING.md)

# Contribuer à Nwasabi

Merci de vouloir aider ! Signaler un bug, proposer une idée, corriger une faute dans la documentation : tout compte. Ce
guide explique comment le projet est organisé, comment le tester, et les règles à suivre pour qu'une contribution soit
acceptée sans aller-retour inutile.

Les échanges suivent le [code de conduite](CODE_OF_CONDUCT.md). Une faille de sécurité ne se signale pas dans une issue :
voir la [politique de sécurité](SECURITY.md).

## Avant de commencer

- **Un bug** : ouvrez une issue avec le formulaire « Bug ». Le plus utile est de quoi le reproduire : le `.nwa` (ou un lien
  vers lui), ce que vous avez fait, ce que vous attendiez. Si l'application se comporte autrement sur une vraie
  calculatrice, dites-le.
- **Une idée ou un changement important** : ouvrez d'abord une issue pour en discuter. Ça évite d'écrire beaucoup de code
  dans une direction que le projet ne prendra pas.
- **Une petite correction** (faute, lien, test manquant) : une pull request directe suffit.

Ce qui est émulé, et ce qui ne l'est volontairement pas, est décrit dans
[Compatibilité et limites](https://nwasabi.org/fr/reference/compatibility) : lisez-la avant de signaler qu'une fonction
manque.

## Le projet en bref

```mermaid
flowchart TB
    subgraph rust ["Crate nwasabi (src/)"]
        cpu["cpu/ : le processeur"]
        memory["memory/, device/ : mémoire et appareil"]
        kernel["kernel/ : le système simulé"]
        link["link/, elf/ : éditeur de liens"]
        session["session/, emulator/ : l'émulation pilotée"]
        hosts["server/, cli/, gdb/, wasm.rs : les hôtes"]
    end
    rust --> wasm["packages/wasm : le module WebAssembly"]
    wasm --> js["packages/js : la bibliothèque JavaScript"]
    js --> web["web/ : l'émulateur (Vue)"]
    web --> docs["docs/ : le site (VitePress), qui embarque l'émulateur"]
```

| Dossier | Contenu |
|---|---|
| `src/` | le cœur en Rust et ses hôtes natifs (serveur, CLI, GDB) |
| `packages/wasm/`, `packages/js/` | les paquets npm `@nwasabi/wasm` et `@nwasabi/js` |
| `web/` | l'émulateur web, en Vue 3 et TypeScript |
| `docs/` | la documentation, publiée sur [nwasabi.org](https://nwasabi.org) : une langue par dossier (`docs/fr/`, `docs/en/`) |
| `tests/` | les tests du cœur et des hôtes, et leurs références (`tests/golden/`) |
| `tools/` | les outils du dépôt : police, gestion des versions… |

Le fonctionnement interne (processeur, mémoire, système, éditeur de liens, vérification) est expliqué dans la partie
[Fonctionnement](https://nwasabi.org/fr/internals/) de la documentation, dont les pages sont aussi dans
[`docs/fr/internals/`](../docs/fr/internals/index.md). C'est le meilleur point de départ avant de modifier le cœur.

## Préparer sa machine

Il faut :

- **Rust** 1.88 ou plus récent (édition 2024), avec la cible WebAssembly :
  `rustup target add wasm32-unknown-unknown` ;
- **Node.js 22** et npm ;
- [**just**](https://github.com/casey/just), qui regroupe toutes les commandes du projet ;
- pour certains tests de GDB, `gdb-multiarch` (ils sont ignorés s'il manque).

Les recettes `just` sont écrites pour un shell Unix : sous Windows, passez par WSL.

```sh
git clone https://github.com/Oignontom8283/nwasabi.git
cd nwasabi
npm install
just ci
```

Si `just ci` passe, tout est prêt.

## Les commandes utiles

Les plus utiles sont ci-dessous ; toutes les commandes du projet, avec leur explication, sont dans le
[`justfile`](../justfile) (`just --list` les affiche).

| Commande | Ce qu'elle fait |
|---|---|
| `just serve --nwa app.nwa` | lance le serveur local avec une application |
| `just emulator` | lance l'émulateur seul, avec rechargement à chaud de l'interface |
| `just cli run app.nwa --json` | lance l'outil en ligne de commande |
| `just docs` | lance le site de documentation en local |
| `just fmt` | formate le code Rust |
| `just clippy` | clippy sur toutes les cibles et features, avertissements refusés |
| `just test` | les tests natifs |
| `just test-wasm` | les mêmes contrôles, sur le module WebAssembly dans Node.js |
| `just test-web` | les tests de l'interface (vitest, DOM simulé) |
| `just ci` | **la séquence rapide à lancer avant chaque pull request** |
| `just check-all` | tout vérifier, y compris les compilations, le site et les paquets npm : long |

### Le corpus d'applications

Une partie des tests tourne sur un **corpus d'applications `.nwa` de tiers**, qui n'est pas dans le dépôt (leurs licences
ne le permettent pas toujours). Sans lui, ces tests sont ignorés avec un message, et le reste passe normalement.

Si vous avez votre propre collection de `.nwa`, placez-la dans `local/nwa/` (ignoré par git) ou désignez-la avec
`just test-corpus chemin/du/dossier`. `NWASABI_REQUIRE_CORPUS=1` rend ces tests obligatoires.

### Les références

Certains tests comparent leur sortie à une **référence enregistrée** dans `tests/golden/` : écrans, transcriptions du
protocole, textes d'erreur, désassemblage. Si votre changement modifie volontairement une sortie, mettez la référence à
jour (`INSTA_UPDATE=always cargo test --test <nom>` pour les fichiers `.snap`, `cd web && npx vitest run -u` pour
l'interface), puis **relisez le diff** de la référence : c'est lui qui montre ce qui a changé.

## Les règles du code

- **Fidélité.** Le processeur doit se comporter exactement comme un Cortex-M7 : une instruction ajoutée ou corrigée
  s'accompagne d'un test, et si possible d'une comparaison avec QEMU (voir
  [la vérification](https://nwasabi.org/fr/internals/verification/)).
- **Déterminisme.** Une même exécution doit donner les mêmes octets, à chaque fois, en natif comme en WebAssembly. Pas
  d'horloge réelle, de hasard ni d'ordre de parcours non déterministe dans le cœur.
- **Pas de panique sur une entrée.** Un fichier `.nwa` ou JSON mal formé, une application qui fait n'importe quoi : le cœur
  renvoie une erreur claire, il ne plante pas.
- **Le cœur ne dépend pas de son hôte.** Ce qui touche au réseau, aux fichiers ou au terminal reste dans les hôtes
  (`server/`, `cli/`, `wasm.rs`) et derrière leurs features.
- **clippy et rustfmt** passent sans avertissement (`just clippy`, `just fmt`).
- **Pas de code recopié** d'un projet dont la licence n'est pas compatible, en particulier du système officiel de la
  calculatrice : la documentation publique et l'observation du comportement suffisent.
- **Tests de l'interface sans navigateur** : vitest avec un DOM simulé, rapides. Pas de Playwright ni de tests de bout en
  bout dans un vrai navigateur.

Le code, les commentaires et les messages du programme (erreurs, sorties de la ligne de commande et du serveur) sont en
anglais. Les textes affichés par la page web viennent de ses fichiers de langue (`web/src/locales/`) : un nouveau texte
va dans chaque langue.

## La documentation

Tout changement visible (une option, un format, un comportement) met à jour la documentation de `docs/` dans la même pull
request. Elle suit quelques règles :

- **en français et en anglais** (`docs/fr/`, `docs/en/`, mêmes fichiers et mêmes titres), avec des mots simples : on
  explique ce qui se passe concrètement avant de donner le terme technique ;
- les **nombres en base 10**, avec des unités lisibles (Kio, Mio), sauf quand l'hexadécimal est le sujet (une adresse, un
  registre) ;
- **jamais de description de l'interface** (boutons, menus, disposition) : elle change trop souvent. La documentation
  décrit les formats, les mécanismes et l'architecture ;
- les liens vers le code utilisent `code:chemin/du/fichier`, que le site transforme en lien vers le dépôt.

`just docs` affiche le site en local pendant l'écriture ; `just check-all` vérifie qu'il se construit sans lien mort.

## Les commits et les branches

Les **messages de commit** sont en anglais, sous la forme `type(portée): sujet`, au présent et en minuscules :

```text
feat(cpu): add the SMLAD instruction
fix(server): reload the page when the .nwa is replaced
docs(guide): explain --gdb-headless
```

Types courants : `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.

- Un changement en **plusieurs commits** se fait sur une branche, fusionnée avec `--no-ff` et un message
  `merge(nom-de-la-branche): …`. Un changement d'un seul commit n'a pas besoin de branche.
- L'**historique doit être propre** : chaque commit a un sens et compile. Avant de proposer une pull request, réécrivez vos
  commits de travail (« wip », « fix typo », « oups ») avec `git rebase -i`.
- **Pas de co-auteur IA** dans les commits (`Co-Authored-By` d'un assistant ou d'un agent).

## Proposer une pull request

1. Partez de la branche principale à jour.
2. Faites votre changement, avec ses tests et sa documentation.
3. Lancez `just ci` : il doit passer.
4. Ouvrez la pull request et remplissez le modèle : **ce qui change et pourquoi**, écrit par vous.

L'intégration continue relance les vérifications (clippy, formatage, versions, tests natifs, WebAssembly et web) : la pull
request ne peut être fusionnée que si elles passent.

## Les versions et les releases

Le numéro de version est le même pour la crate, les paquets npm et les exemples de la documentation ; `just version-check`
le vérifie. Les releases sont faites par le mainteneur :

1. `just version <patch|minor|major> ["message du commit"]` passe à la version suivante partout, met à jour les références
   qui la contiennent, et crée le commit (sans tag ni push).
2. Le commit poussé, une **release GitHub est rédigée à la main**, avec un tag `vX.Y.Z` égal à la version : sa description
   tient lieu de journal des changements.
3. Sa publication déclenche le reste : vérification du tag, vérifications complètes, binaires de chaque système, fichiers
   joints à la release, publication sur crates.io et npm, mise en ligne du site.

## L'IA dans vos contributions

Vu la taille et la complexité du projet, l'IA est autorisée, et utilisée, pour son développement. Ces règles ne valent que
pour ce dépôt :

- Vous êtes **l'auteur** de votre contribution, et le seul à en répondre : pas un agent IA.
- Vous n'êtes **pas obligé de dire** si vous avez utilisé l'IA ou non, ni dans vos commits ni dans vos pull requests.
- **Relisez** ce qui a été généré, vérifiez que ça marche et que les tests et clippy passent. L'IA est bonne techniquement ;
  la facilité d'utilisation et le bon niveau d'abstraction, c'est votre travail.
- **Pas de co-auteur IA** dans les commits, et un historique propre, pas un enchevêtrement de branches : réécrivez-le si
  besoin (l'IA sait très bien le faire quand on le lui demande).
- L'IA peut rédiger la description des **modifications techniques** d'une pull request, mais s'il vous plaît, écrivez
  **vous-même le corps** de la pull request : ce que vous avez voulu faire et pourquoi.
- Donnez à votre IA les consignes ci-dessous comme des obligations.

## Consignes pour les agents IA

Si vous utilisez une IA, donnez-lui cette section comme **obligations**, avec le reste de ce guide.

À l'agent :

1. Lis ce guide en entier, et les pages de `docs/fr/internals/` qui concernent la partie que tu modifies, **avant** d'écrire
   du code.
2. Ne commite rien et ne pousse rien sans que la personne te l'ait demandé. **N'ajoute jamais de ligne `Co-Authored-By`**,
   ni aucune mention d'IA dans les commits.
3. Respecte le format des commits (`type(portée): sujet`, en anglais) et garde un historique propre : peu de commits, chacun
   avec un sens.
4. Après chaque changement, lance `just ci` et corrige ce qui échoue. Ne désactive jamais un test, un avertissement clippy
   ou une vérification pour faire passer la suite. Ne mets pas à jour une référence de `tests/golden/` sans expliquer à la
   personne pourquoi la sortie a changé.
5. Écris un test pour chaque bug corrigé et chaque comportement ajouté.
6. Ne fais pas plus que ce qui est demandé : pas de refactorisation, de dépendance ou de fichier en plus sans accord.
7. Le code, les commentaires et les messages sont en **anglais** ; la documentation est en **français et en anglais** et
   suit les règles ci-dessus (base 10, mots simples, **jamais de description de l'interface**).
8. N'ajoute pas de test qui lance un navigateur.
9. Ne recopie pas de code d'un autre projet sans vérifier que sa licence le permet, et jamais du système officiel de la
   calculatrice.
10. Quand tu n'es pas sûr d'un comportement du vrai processeur ou de la vraie calculatrice, dis-le au lieu de deviner.

## Licence des contributions

En proposant une contribution, vous acceptez qu'elle soit publiée sous la licence de la partie du dépôt qu'elle modifie :
AGPL-3.0 avec l'exception de liaison pour le cœur et `@nwasabi/wasm`, MIT ou Apache-2.0 au choix pour `@nwasabi/js` et la
police Nwasabi Pixels (voir le [README](../README_FR.md#licence)).
