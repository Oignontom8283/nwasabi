// Le numéro de version du projet, écrit à plusieurs endroits qui doivent rester d'accord : la crate (`Cargo.toml`,
// `Cargo.lock`), les quatre paquets npm de l'espace de travail (`package.json`, `package-lock.json`) et les exemples de
// la documentation qui le citent.
//
//   node tools/version.mjs check              vérifie que tous les endroits ont la même version (code 1 sinon)
//   node tools/version.mjs check --tag v1.2.0 vérifie aussi qu'elle est celle du tag (avec ou sans `v`)
//   node tools/version.mjs current            affiche la version
//   node tools/version.mjs bump <niveau>      passe à la version suivante partout et l'affiche ;
//                                             niveau : patch (ou fix), minor, major, ou une version X.Y.Z
//
// `just version` s'en sert pour changer de version (voir le justfile). Rien ici ne lance git ni cargo.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (path) => readFileSync(join(root, path), "utf8");
const write = (path, text) => writeFileSync(join(root, path), text);

/** Les paquets npm de l'espace de travail : leur `package.json` et leur entrée dans `package-lock.json`. */
const WORKSPACES = ["packages/js", "packages/wasm", "web", "docs"];
/** Les pages de la documentation dont l'exemple cite la version (`"created_by": "nwasabi 1.0.0"`). */
const DOC_EXAMPLES = ["fr", "en"].flatMap((lang) => [`docs/${lang}/reference/formats/nds.md`, `docs/${lang}/reference/formats/nrp.md`]);

const SEMVER = /^\d+\.\d+\.\d+$/;

/** Chaque endroit : comment y lire la version, et comment l'y écrire. */
const places = [
  {
    name: "Cargo.toml",
    get: () => read("Cargo.toml").match(/^\[package\][^[]*?^version = "([^"]+)"/m)?.[1],
    set: (v) => write("Cargo.toml", read("Cargo.toml").replace(/^(\[package\][^[]*?^version = ")[^"]+(")/m, `$1${v}$2`)),
  },
  {
    name: "Cargo.lock",
    get: () => read("Cargo.lock").match(/^name = "nwasabi"\nversion = "([^"]+)"/m)?.[1],
    set: (v) => write("Cargo.lock", read("Cargo.lock").replace(/^(name = "nwasabi"\nversion = ")[^"]+(")/m, `$1${v}$2`)),
  },
  ...WORKSPACES.map((dir) => ({
    name: `${dir}/package.json`,
    get: () => JSON.parse(read(`${dir}/package.json`)).version,
    // Le texte est modifié en place (pas réécrit depuis le JSON) : l'ordre et la mise en forme restent ceux du fichier.
    set: (v) => write(`${dir}/package.json`, read(`${dir}/package.json`).replace(/("version":\s*")[^"]+(")/, `$1${v}$2`)),
  })),
  ...WORKSPACES.map((dir) => ({
    name: `package-lock.json (${dir})`,
    get: () => JSON.parse(read("package-lock.json")).packages[dir]?.version,
    set: (v) => {
      const lock = JSON.parse(read("package-lock.json"));
      lock.packages[dir].version = v;
      write("package-lock.json", `${JSON.stringify(lock, null, 2)}\n`);
    },
  })),
  ...DOC_EXAMPLES.map((path) => ({
    name: path,
    get: () => read(path).match(/"created_by": "nwasabi ([^"]+)"/)?.[1],
    set: (v) => write(path, read(path).replace(/("created_by": "nwasabi )[^"]+(")/g, `$1${v}$2`)),
  })),
];

/** La version de chaque endroit ; arrête tout si l'un d'eux est introuvable. */
function versions() {
  return places.map((place) => {
    const version = place.get();
    if (!version) fail(`${place.name} : version introuvable`);
    return { name: place.name, version };
  });
}

/** La version commune, ou la liste des désaccords. */
function common() {
  const found = versions();
  const reference = found[0].version;
  const different = found.filter((f) => f.version !== reference);
  if (different.length) {
    const lines = found.map((f) => `  ${f.version.padEnd(12)} ${f.name}`).join("\n");
    fail(`les versions ne sont pas toutes les mêmes :\n${lines}\nCorriger à la main, ou repartir d'un état cohérent et utiliser « just version ».`);
  }
  if (!SEMVER.test(reference)) fail(`version « ${reference} » : trois nombres séparés par des points attendus (1.2.3)`);
  return reference;
}

function next(version, level) {
  const [major, minor, patch] = version.split(".").map(Number);
  switch (level) {
    case "patch":
    case "fix":
      return `${major}.${minor}.${patch + 1}`;
    case "minor":
      return `${major}.${minor + 1}.0`;
    case "major":
      return `${major + 1}.0.0`;
    default:
      // Une version explicite (X.Y.Z), pour sauter à un numéro précis.
      if (/^\d+\.\d+\.\d+$/.test(level ?? "")) return level;
      fail(`niveau « ${level ?? ""} » : patch (ou fix), minor, major ou une version X.Y.Z attendu`);
  }
}

function fail(message) {
  console.error(`version : ${message}`);
  process.exit(1);
}

const [command, ...args] = process.argv.slice(2);
if (command === "current") {
  console.log(common());
} else if (command === "check") {
  const version = common();
  const tagIndex = args.indexOf("--tag");
  if (tagIndex >= 0) {
    const tag = args[tagIndex + 1] ?? fail("--tag demande un nom de tag");
    if (tag.replace(/^v/, "") !== version) fail(`le tag ${tag} ne correspond pas à la version du code, ${version}`);
  }
  console.log(`version ${version} : tous les endroits sont d'accord${tagIndex >= 0 ? ", et le tag aussi" : ""}`);
} else if (command === "bump") {
  const target = next(common(), args[0]);
  for (const place of places) place.set(target);
  if (common() !== target) fail("la nouvelle version n'a pas été écrite partout");
  console.log(target);
} else {
  fail("commande attendue : check [--tag TAG], current ou bump <patch|fix|minor|major|X.Y.Z>");
}
