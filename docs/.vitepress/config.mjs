import { defineConfig } from "vitepress";
import { withMermaid } from "vitepress-plugin-mermaid";
import { codeLinks } from "./codeLinks.mjs";

// Site vitrine de nwasabi : documentation et tutoriels (pour l'instant, seulement l'accueil), avec
// l'émulateur dans le même site statique, à l'adresse /emulator/.
//
// L'émulateur n'est pas une page VitePress : c'est le site de `web/`, construit par `just site` dans
// `docs/public/emulator/` (VitePress recopie `public/` tel quel à la racine du site construit).
// Les liens qui y mènent portent `target: "_self"` pour que VitePress les laisse au navigateur
// au lieu de les traiter comme une page de son routeur.
//
// `SITE_BASE` règle le chemin de publication quand le site n'est pas à la racine du domaine
// (le site officiel, nwasabi.org, l'est : la CI pousse le site construit sur la branche `gh-pages`, que Cloudflare Pages publie).
const base = process.env.SITE_BASE ?? "/";

// Les paramètres d'adresse qui désignent un fichier à ouvrir dans l'émulateur (voir docs/fr/guide/emulateur-web.md). `lang` n'en fait pas partie : sur une page de la documentation, il appartiendra à la langue de la documentation.
const EMULATOR_PARAMS = ["nwa", "data", "nmk", "nfs", "nds", "flash", "model", "firmware"];

// En développement, le serveur de VitePress répond à `/emulator/` avec sa propre application (donc sa
// page 404) : il ne sert que les fichiers exacts de `public/`, pas l'`index.html` d'un dossier. Ce plugin
// (inutile dans le site construit, où le serveur statique s'en charge) renvoie la page de l'émulateur.
const emulatorIndex = {
  name: "nwasabi-emulator-index",
  configureServer(server) {
    server.middlewares.use((request, _response, next) => {
      const [path, query = ""] = (request.url ?? "").split("?");
      const folder = `${base}emulator`;
      if (path === folder || path === `${folder}/`) {
        request.url = `${folder}/index.html${query ? `?${query}` : ""}`;
      }
      next();
    });
  },
};

// `withMermaid` rend les blocs ```mermaid des pages en schémas.
export default withMermaid(defineConfig({
  lang: "fr",
  title: "Nwasabi",
  description: "Émulateur d'applications externes NumWorks (.nwa) en Rust et WebAssembly",
  base,
  cleanUrls: true,
  // Les liens `code:chemin#symbole` des pages pointent vers les lignes du code (voir codeLinks.mjs) ; un symbole disparu fait échouer la construction.
  markdown: { config: (md) => md.use(codeLinks) },
  lastUpdated: true,
  // Le titre de chaque page vient de son en-tête (`title`) : « Page | Nwasabi » dans l'onglet.
  titleTemplate: ":title | Nwasabi",
  // Étiquettes en SVG et police de repli : en HTML, les styles de VitePress (interligne des paragraphes) font couper le texte des nœuds.
  mermaid: { fontFamily: "sans-serif", htmlLabels: false, flowchart: { htmlLabels: false, padding: 16, nodeSpacing: 40, rankSpacing: 60 } },
  // Mermaid et ses dépendances (CommonJS) doivent être préparées par Vite en développement, sinon la page reste blanche.
  // Les schémas de Mermaid sont chargés à la demande, page par page : leurs gros fichiers ne pèsent pas sur les autres pages.
  // `allowedHosts: true` : le serveur de dev répond quel que soit le nom de domaine utilisé (tunnel, nom local…).
  vite: { plugins: [emulatorIndex], server: { allowedHosts: true }, optimizeDeps: { include: ["mermaid"] }, build: { chunkSizeWarningLimit: 1000 } },
  // Les logos sont ceux de `assets/logo/` : `just docs-emulator` les copie dans `public/` (VitePress ne sert que ce dossier).
  // L'icône de l'onglet est la version à fond arrondi ; le logo de la barre et de l'accueil, la version sans fond.
  // Une page de documentation ouverte avec un paramètre de l'émulateur (`?nwa=…`, `?flash=…`) est envoyée vers l'émulateur, paramètres
  // et ancre conservés. Le script est le même pour toutes les pages : le chemin de l'émulateur vient de `base`.
  head: [
    ["link", { rel: "icon", type: "image/svg+xml", href: `${base}logo-bordered.svg` }],
    ["meta", { name: "author", content: "Oignontom8283" }],
    ["meta", { name: "keywords", content: "NumWorks, émulateur, nwa, Epsilon, WebAssembly, Rust, Cortex-M7, GDB, débogueur" }],
    ["meta", { name: "theme-color", content: "#74AD3A" }],
    ["meta", { property: "og:site_name", content: "Nwasabi" }],
    ["meta", { property: "og:type", content: "website" }],
    ["meta", { name: "twitter:card", content: "summary" }],
    [
      "script",
      {},
      `(() => { const p = new URLSearchParams(location.search); if (${JSON.stringify(EMULATOR_PARAMS)}.some((k) => p.has(k))) location.replace(${JSON.stringify(`${base}emulator/`)} + location.search + location.hash); })()`,
    ],
  ],
  // Une langue par dossier : `docs/fr/` donne `/fr/…`, et l'anglais viendra dans `docs/en/` (`/en/…`). Les adresses ont toutes un
  // préfixe de langue, pour qu'un lien écrit aujourd'hui reste valable quand une langue s'ajoute ; `/` choisit la langue du
  // navigateur (docs/index.md). L'émulateur, à `/emulator/`, est commun aux langues.
  locales: {
    fr: {
      label: "Français",
      lang: "fr",
      link: "/fr/",
      title: "Nwasabi",
      description: "Émulateur d'applications externes NumWorks (.nwa) en Rust et WebAssembly",
      themeConfig: {
        nav: [
          { text: "Émulateur", link: "/emulator/", target: "_self" },
          { text: "Guide", link: "/fr/guide/" },
          { text: "Référence", link: "/fr/reference/compatibilite" },
          { text: "Fonctionnement", link: "/fr/fonctionnement/" },
        ],
        sidebar: {
          "/fr/guide/": [
            {
              text: "Guide",
              items: [
                { text: "Premiers pas", link: "/fr/guide/" },
                { text: "Écrire une application", link: "/fr/guide/ecrire-une-application" },
                { text: "L'émulateur web", link: "/fr/guide/emulateur-web" },
                { text: "Le serveur", link: "/fr/guide/serveur" },
                { text: "La ligne de commande", link: "/fr/guide/cli" },
              ],
            },
            {
              text: "Déboguer",
              items: [
                { text: "Dans l'émulateur", link: "/fr/guide/deboguer-emulateur" },
                { text: "En C, C++ et Rust", link: "/fr/guide/deboguer-c-cpp-rust" },
              ],
            },
            {
              text: "Applications",
              items: [{ text: "Exécuter KhiCAS", link: "/fr/guide/khicas" }],
            },
          ],
          "/fr/reference/": [
            {
              text: "Référence",
              items: [
                { text: "Compatibilité et limites", link: "/fr/reference/compatibilite" },
                { text: "Technologies prises en charge", link: "/fr/reference/technologies" },
                { text: "Modèles et mémoire", link: "/fr/reference/modeles-memoire" },
                { text: "Appels système", link: "/fr/reference/appels-systeme" },
                { text: "Données auxiliaires en flash", link: "/fr/reference/donnees-flash" },
                { text: "Protocole de session", link: "/fr/reference/protocole-session" },
                { text: "Bibliothèque JavaScript", link: "/fr/reference/bibliotheque-js" },
              ],
            },
            {
              text: "Formats de fichiers",
              link: "/fr/reference/formats/",
              items: [
                { text: "Vue d'ensemble", link: "/fr/reference/formats/" },
                { text: ".nmk : touches", link: "/fr/reference/formats/nmk" },
                { text: ".nfs : fichiers", link: "/fr/reference/formats/nfs" },
                { text: ".nfd : données en flash", link: "/fr/reference/formats/nfd" },
                { text: ".nds : état", link: "/fr/reference/formats/nds" },
                { text: ".nrp : enregistrement", link: "/fr/reference/formats/nrp" },
              ],
            },
          ],
          "/fr/fonctionnement/": [
            {
              text: "Fonctionnement",
              items: [{ text: "Vue d'ensemble", link: "/fr/fonctionnement/" }],
            },
            {
              text: "Introduction à l'émulation",
              collapsed: false,
              items: [
                { text: "Présentation", link: "/fr/fonctionnement/introduction/" },
                { text: "Un processeur", link: "/fr/fonctionnement/introduction/processeur" },
                { text: "La mémoire", link: "/fr/fonctionnement/introduction/memoire" },
                { text: "Du source au programme", link: "/fr/fonctionnement/introduction/du-source-au-programme" },
                { text: "Émuler", link: "/fr/fonctionnement/introduction/emuler" },
              ],
            },
            {
              text: "Processeur",
              collapsed: false,
              items: [
                { text: "Le processeur", link: "/fr/fonctionnement/processeur/" },
                { text: "Décodage et cache", link: "/fr/fonctionnement/processeur/decodage" },
                { text: "Exécution", link: "/fr/fonctionnement/processeur/execution" },
                { text: "Virgule flottante", link: "/fr/fonctionnement/processeur/virgule-flottante" },
                { text: "Exceptions et fautes", link: "/fr/fonctionnement/processeur/exceptions" },
                { text: "Désassembleur", link: "/fr/fonctionnement/processeur/desassembleur" },
              ],
            },
            {
              text: "Mémoire et appareil",
              collapsed: false,
              items: [
                { text: "La mémoire", link: "/fr/fonctionnement/memoire/" },
                { text: "L'appareil", link: "/fr/fonctionnement/memoire/appareil" },
              ],
            },
            {
              text: "Noyau simulé",
              collapsed: false,
              items: [
                { text: "Le noyau", link: "/fr/fonctionnement/noyau/" },
                { text: "Appels système", link: "/fr/fonctionnement/noyau/appels-systeme" },
                { text: "Écran et police", link: "/fr/fonctionnement/noyau/ecran-et-police" },
                { text: "Clavier et événements", link: "/fr/fonctionnement/noyau/clavier" },
                { text: "Fichiers", link: "/fr/fonctionnement/noyau/fichiers" },
              ],
            },
            {
              text: "Édition de liens",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/fonctionnement/edition-de-liens/" },
                { text: "Lecture ELF", link: "/fr/fonctionnement/edition-de-liens/elf" },
                { text: "Symboles et sections", link: "/fr/fonctionnement/edition-de-liens/symboles" },
                { text: "Placement", link: "/fr/fonctionnement/edition-de-liens/placement" },
                { text: "Relocations", link: "/fr/fonctionnement/edition-de-liens/relocations" },
                { text: "Le runtime EADK", link: "/fr/fonctionnement/edition-de-liens/runtime" },
                { text: "Application et ELF", link: "/fr/fonctionnement/edition-de-liens/application" },
              ],
            },
            {
              text: "Exécution",
              collapsed: false,
              items: [{ text: "L'exécution coopérative", link: "/fr/fonctionnement/execution/" }],
            },
            {
              text: "Débogage",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/fonctionnement/debogage/" },
                { text: "DWARF", link: "/fr/fonctionnement/debogage/dwarf" },
                { text: "Pile d'appels", link: "/fr/fonctionnement/debogage/pile" },
                { text: "Expressions", link: "/fr/fonctionnement/debogage/expressions" },
                { text: "C++ et Rust", link: "/fr/fonctionnement/debogage/langages" },
                { text: "Historique", link: "/fr/fonctionnement/debogage/historique" },
                { text: "La session", link: "/fr/fonctionnement/debogage/session" },
                { text: "Serveur GDB", link: "/fr/fonctionnement/debogage/gdb" },
              ],
            },
            {
              text: "Hôtes",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/fonctionnement/hotes/" },
                { text: "WebAssembly", link: "/fr/fonctionnement/hotes/wasm" },
                { text: "La page web", link: "/fr/fonctionnement/hotes/web" },
                { text: "Le serveur", link: "/fr/fonctionnement/hotes/serveur" },
                { text: "Bibliothèque JavaScript", link: "/fr/fonctionnement/hotes/bibliotheque-js" },
              ],
            },
            {
              text: "Vérification",
              items: [{ text: "Vérification", link: "/fr/fonctionnement/verification/" }],
            },
          ],
        },
        outline: { level: [2, 3], label: "Sur cette page" },
        docFooter: { prev: "Page précédente", next: "Page suivante" },
        lastUpdated: { text: "Dernière modification" },
        returnToTopLabel: "Retour en haut",
        sidebarMenuLabel: "Menu",
        darkModeSwitchLabel: "Thème",
        editLink: { pattern: "https://github.com/Oignontom8283/nwasabi/edit/main/docs/:path", text: "Modifier cette page" },
      },
    },
    // L'anglais n'a encore que sa page d'accueil, qui renvoie vers la documentation française.
    en: {
      label: "English",
      lang: "en",
      link: "/en/",
      title: "Nwasabi",
      description: "NumWorks emulator for .nwa apps, in Rust and WebAssembly",
      themeConfig: {
        nav: [
          { text: "Emulator", link: "/emulator/?lang=en", target: "_self" },
          { text: "Documentation (French)", link: "/fr/guide/" },
        ],
      },
    },
  },
  themeConfig: {
    logo: "/logo.svg",
    // Le sélecteur de langue mène à l'accueil de l'autre langue, pas à la même page : tant que les pages anglaises ne sont pas
    // écrites, la même page n'existe pas. À passer à `true` quand les deux langues ont les mêmes pages.
    i18nRouting: false,
    search: { provider: "local" },
    socialLinks: [{ icon: "github", link: "https://github.com/Oignontom8283/nwasabi" }],
  },
  // Chaque page reprend son titre et sa description dans les balises sociales (`og:`, `twitter:`).
  transformPageData(pageData) {
    const locale = { fr: "fr_FR", en: "en_US" }[pageData.relativePath.split("/")[0]];
    if (locale) (pageData.frontmatter.head ??= []).push(["meta", { property: "og:locale", content: locale }]);
    const { title, description } = pageData.frontmatter.title ? pageData.frontmatter : pageData;
    const head = (pageData.frontmatter.head ??= []);
    if (title) {
      head.push(["meta", { property: "og:title", content: `${title} | Nwasabi` }]);
      head.push(["meta", { name: "twitter:title", content: `${title} | Nwasabi` }]);
    }
    if (description) {
      head.push(["meta", { property: "og:description", content: description }]);
      head.push(["meta", { name: "twitter:description", content: description }]);
    }
  },
}));
