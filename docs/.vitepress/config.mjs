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

// Les paramètres d'adresse qui désignent un fichier à ouvrir dans l'émulateur (voir docs/fr/guide/web-emulator.md). `lang` n'en fait pas partie : sur une page de la documentation, il appartiendra à la langue de la documentation.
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
  // Une langue par dossier : `docs/fr/` donne `/fr/…`, `docs/en/` donne `/en/…`, avec les mêmes chemins. Les adresses ont toutes un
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
          { text: "Référence", link: "/fr/reference/compatibility" },
          { text: "Fonctionnement", link: "/fr/internals/" },
        ],
        sidebar: {
          "/fr/guide/": [
            {
              text: "Guide",
              items: [
                { text: "Premiers pas", link: "/fr/guide/" },
                { text: "Écrire une application", link: "/fr/guide/write-an-app" },
                { text: "L'émulateur web", link: "/fr/guide/web-emulator" },
                { text: "Le serveur", link: "/fr/guide/server" },
                { text: "La ligne de commande", link: "/fr/guide/cli" },
              ],
            },
            {
              text: "Déboguer",
              items: [
                { text: "Dans l'émulateur", link: "/fr/guide/debug-in-emulator" },
                { text: "En C, C++ et Rust", link: "/fr/guide/debug-c-cpp-rust" },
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
                { text: "Compatibilité et limites", link: "/fr/reference/compatibility" },
                { text: "Technologies prises en charge", link: "/fr/reference/technologies" },
                { text: "Modèles et mémoire", link: "/fr/reference/models-and-memory" },
                { text: "Appels système", link: "/fr/reference/system-calls" },
                { text: "Données auxiliaires en flash", link: "/fr/reference/flash-data" },
                { text: "Protocole de session", link: "/fr/reference/session-protocol" },
                { text: "Bibliothèque JavaScript", link: "/fr/reference/js-library" },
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
          "/fr/internals/": [
            {
              text: "Fonctionnement",
              items: [{ text: "Vue d'ensemble", link: "/fr/internals/" }],
            },
            {
              text: "Introduction à l'émulation",
              collapsed: false,
              items: [
                { text: "Présentation", link: "/fr/internals/introduction/" },
                { text: "Un processeur", link: "/fr/internals/introduction/processor" },
                { text: "La mémoire", link: "/fr/internals/introduction/memory" },
                { text: "Du source au programme", link: "/fr/internals/introduction/from-source-to-program" },
                { text: "Émuler", link: "/fr/internals/introduction/emulating" },
              ],
            },
            {
              text: "Processeur",
              collapsed: false,
              items: [
                { text: "Le processeur", link: "/fr/internals/processor/" },
                { text: "Décodage et cache", link: "/fr/internals/processor/decoding" },
                { text: "Exécution", link: "/fr/internals/processor/execution" },
                { text: "Virgule flottante", link: "/fr/internals/processor/floating-point" },
                { text: "Exceptions et fautes", link: "/fr/internals/processor/exceptions" },
                { text: "Désassembleur", link: "/fr/internals/processor/disassembler" },
              ],
            },
            {
              text: "Mémoire et appareil",
              collapsed: false,
              items: [
                { text: "La mémoire", link: "/fr/internals/memory/" },
                { text: "L'appareil", link: "/fr/internals/memory/device" },
              ],
            },
            {
              text: "Noyau simulé",
              collapsed: false,
              items: [
                { text: "Le noyau", link: "/fr/internals/kernel/" },
                { text: "Appels système", link: "/fr/internals/kernel/system-calls" },
                { text: "Écran et police", link: "/fr/internals/kernel/screen-and-font" },
                { text: "Clavier et événements", link: "/fr/internals/kernel/keyboard" },
                { text: "Fichiers", link: "/fr/internals/kernel/files" },
              ],
            },
            {
              text: "Édition de liens",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/internals/linking/" },
                { text: "Lecture ELF", link: "/fr/internals/linking/elf" },
                { text: "Symboles et sections", link: "/fr/internals/linking/symbols" },
                { text: "Placement", link: "/fr/internals/linking/placement" },
                { text: "Relocations", link: "/fr/internals/linking/relocations" },
                { text: "Le runtime EADK", link: "/fr/internals/linking/runtime" },
                { text: "Application et ELF", link: "/fr/internals/linking/application" },
              ],
            },
            {
              text: "Exécution",
              collapsed: false,
              items: [{ text: "L'exécution coopérative", link: "/fr/internals/execution/" }],
            },
            {
              text: "Débogage",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/internals/debugging/" },
                { text: "DWARF", link: "/fr/internals/debugging/dwarf" },
                { text: "Pile d'appels", link: "/fr/internals/debugging/stack" },
                { text: "Expressions", link: "/fr/internals/debugging/expressions" },
                { text: "C++ et Rust", link: "/fr/internals/debugging/languages" },
                { text: "Historique", link: "/fr/internals/debugging/history" },
                { text: "La session", link: "/fr/internals/debugging/session" },
                { text: "Serveur GDB", link: "/fr/internals/debugging/gdb" },
              ],
            },
            {
              text: "Hôtes",
              collapsed: false,
              items: [
                { text: "Vue d'ensemble", link: "/fr/internals/hosts/" },
                { text: "WebAssembly", link: "/fr/internals/hosts/wasm" },
                { text: "La page web", link: "/fr/internals/hosts/web" },
                { text: "Le serveur", link: "/fr/internals/hosts/server" },
                { text: "Bibliothèque JavaScript", link: "/fr/internals/hosts/js-library" },
              ],
            },
            {
              text: "Vérification",
              items: [{ text: "Vérification", link: "/fr/internals/verification/" }],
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
    en: {
      label: "English",
      lang: "en",
      link: "/en/",
      title: "Nwasabi",
      description: "NumWorks emulator for .nwa apps, in Rust and WebAssembly",
      themeConfig: {
        nav: [
          { text: "Emulator", link: "/emulator/?lang=en", target: "_self" },
          { text: "Guide", link: "/en/guide/" },
          { text: "Reference", link: "/en/reference/compatibility" },
          { text: "How it works", link: "/en/internals/" },
        ],
        sidebar: {
          "/en/guide/": [
            {
              text: "Guide",
              items: [
                { text: "Getting started", link: "/en/guide/" },
                { text: "Writing an app", link: "/en/guide/write-an-app" },
                { text: "The web emulator", link: "/en/guide/web-emulator" },
                { text: "The server", link: "/en/guide/server" },
                { text: "The command line", link: "/en/guide/cli" },
              ],
            },
            {
              text: "Debugging",
              items: [
                { text: "In the emulator", link: "/en/guide/debug-in-emulator" },
                { text: "In C, C++ and Rust", link: "/en/guide/debug-c-cpp-rust" },
              ],
            },
            {
              text: "Apps",
              items: [{ text: "Running KhiCAS", link: "/en/guide/khicas" }],
            },
          ],
          "/en/reference/": [
            {
              text: "Reference",
              items: [
                { text: "Compatibility and limits", link: "/en/reference/compatibility" },
                { text: "Supported technologies", link: "/en/reference/technologies" },
                { text: "Models and memory", link: "/en/reference/models-and-memory" },
                { text: "System calls", link: "/en/reference/system-calls" },
                { text: "Auxiliary flash data", link: "/en/reference/flash-data" },
                { text: "Session protocol", link: "/en/reference/session-protocol" },
                { text: "JavaScript library", link: "/en/reference/js-library" },
              ],
            },
            {
              text: "File formats",
              link: "/en/reference/formats/",
              items: [
                { text: "Overview", link: "/en/reference/formats/" },
                { text: ".nmk: keys", link: "/en/reference/formats/nmk" },
                { text: ".nfs: files", link: "/en/reference/formats/nfs" },
                { text: ".nfd: flash data", link: "/en/reference/formats/nfd" },
                { text: ".nds: state", link: "/en/reference/formats/nds" },
                { text: ".nrp: recording", link: "/en/reference/formats/nrp" },
              ],
            },
          ],
          "/en/internals/": [
            {
              text: "How it works",
              items: [{ text: "Overview", link: "/en/internals/" }],
            },
            {
              text: "Introduction to emulation",
              collapsed: false,
              items: [
                { text: "Overview", link: "/en/internals/introduction/" },
                { text: "A processor", link: "/en/internals/introduction/processor" },
                { text: "Memory", link: "/en/internals/introduction/memory" },
                { text: "From source to program", link: "/en/internals/introduction/from-source-to-program" },
                { text: "Emulating", link: "/en/internals/introduction/emulating" },
              ],
            },
            {
              text: "Processor",
              collapsed: false,
              items: [
                { text: "The processor", link: "/en/internals/processor/" },
                { text: "Decoding and cache", link: "/en/internals/processor/decoding" },
                { text: "Execution", link: "/en/internals/processor/execution" },
                { text: "Floating point", link: "/en/internals/processor/floating-point" },
                { text: "Exceptions and faults", link: "/en/internals/processor/exceptions" },
                { text: "Disassembler", link: "/en/internals/processor/disassembler" },
              ],
            },
            {
              text: "Memory and device",
              collapsed: false,
              items: [
                { text: "Memory", link: "/en/internals/memory/" },
                { text: "The device", link: "/en/internals/memory/device" },
              ],
            },
            {
              text: "Simulated kernel",
              collapsed: false,
              items: [
                { text: "The kernel", link: "/en/internals/kernel/" },
                { text: "System calls", link: "/en/internals/kernel/system-calls" },
                { text: "Screen and font", link: "/en/internals/kernel/screen-and-font" },
                { text: "Keyboard and events", link: "/en/internals/kernel/keyboard" },
                { text: "Files", link: "/en/internals/kernel/files" },
              ],
            },
            {
              text: "Linking",
              collapsed: false,
              items: [
                { text: "Overview", link: "/en/internals/linking/" },
                { text: "Reading ELF", link: "/en/internals/linking/elf" },
                { text: "Symbols and sections", link: "/en/internals/linking/symbols" },
                { text: "Layout", link: "/en/internals/linking/placement" },
                { text: "Relocations", link: "/en/internals/linking/relocations" },
                { text: "The EADK runtime", link: "/en/internals/linking/runtime" },
                { text: "App and ELF", link: "/en/internals/linking/application" },
              ],
            },
            {
              text: "Execution",
              collapsed: false,
              items: [{ text: "Cooperative execution", link: "/en/internals/execution/" }],
            },
            {
              text: "Debugging",
              collapsed: false,
              items: [
                { text: "Overview", link: "/en/internals/debugging/" },
                { text: "DWARF", link: "/en/internals/debugging/dwarf" },
                { text: "Call stack", link: "/en/internals/debugging/stack" },
                { text: "Expressions", link: "/en/internals/debugging/expressions" },
                { text: "C++ and Rust", link: "/en/internals/debugging/languages" },
                { text: "History", link: "/en/internals/debugging/history" },
                { text: "The session", link: "/en/internals/debugging/session" },
                { text: "GDB server", link: "/en/internals/debugging/gdb" },
              ],
            },
            {
              text: "Hosts",
              collapsed: false,
              items: [
                { text: "Overview", link: "/en/internals/hosts/" },
                { text: "WebAssembly", link: "/en/internals/hosts/wasm" },
                { text: "The web page", link: "/en/internals/hosts/web" },
                { text: "The server", link: "/en/internals/hosts/server" },
                { text: "JavaScript library", link: "/en/internals/hosts/js-library" },
              ],
            },
            {
              text: "Verification",
              items: [{ text: "Verification", link: "/en/internals/verification/" }],
            },
          ],
        },
        outline: { level: [2, 3] },
        editLink: { pattern: "https://github.com/Oignontom8283/nwasabi/edit/main/docs/:path", text: "Edit this page" },
      },
    },
  },
  themeConfig: {
    logo: "/logo.svg",
    // Le sélecteur de langue mène à la même page dans l'autre langue : les deux langues ont les mêmes chemins.
    i18nRouting: true,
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
