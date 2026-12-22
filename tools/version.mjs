// The project's version number, written in several places that must stay in agreement: the crate (`Cargo.toml`,
// `Cargo.lock`), the four npm packages of the workspace (`package.json`, `package-lock.json`) and the
// documentation examples that quote it.
//
//   node tools/version.mjs check              checks that all places have the same version (exit code 1 otherwise)
//   node tools/version.mjs check --tag v1.2.0 also checks that it is the tag's (with or without `v`)
//   node tools/version.mjs current            prints the version
//   node tools/version.mjs bump <level>       moves to the next version everywhere and prints it;
//                                             level: patch (or fix), minor, major, or an X.Y.Z version
//
// `just version` uses it to change version (see the justfile). Nothing here runs git or cargo.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const read = (path) => readFileSync(join(root, path), "utf8");
const write = (path, text) => writeFileSync(join(root, path), text);

/** The workspace's npm packages: their `package.json` and their entry in `package-lock.json`. */
const WORKSPACES = ["packages/js", "packages/wasm", "web", "docs"];
/** The documentation pages whose example quotes the version (`"created_by": "nwasabi 1.0.0"`). */
const DOC_EXAMPLES = ["fr", "en"].flatMap((lang) => [`docs/${lang}/reference/formats/nds.md`, `docs/${lang}/reference/formats/nrp.md`]);

const SEMVER = /^\d+\.\d+\.\d+$/;

/** Each place: how to read the version there, and how to write it. */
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
    // The text is modified in place (not rewritten from the JSON): the order and formatting stay those of the file.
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

/** The version of each place; stops everything if one of them cannot be found. */
function versions() {
  return places.map((place) => {
    const version = place.get();
    if (!version) fail(`${place.name}: version not found`);
    return { name: place.name, version };
  });
}

/** The common version, or the list of disagreements. */
function common() {
  const found = versions();
  const reference = found[0].version;
  const different = found.filter((f) => f.version !== reference);
  if (different.length) {
    const lines = found.map((f) => `  ${f.version.padEnd(12)} ${f.name}`).join("\n");
    fail(`the versions are not all the same:\n${lines}\nFix by hand, or start again from a consistent state and use \`just version\`.`);
  }
  if (!SEMVER.test(reference)) fail(`version \`${reference}\`: three numbers separated by dots expected (1.2.3)`);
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
      // An explicit version (X.Y.Z), to jump to a specific number.
      if (/^\d+\.\d+\.\d+$/.test(level ?? "")) return level;
      fail(`level \`${level ?? ""}\`: patch (or fix), minor, major or an X.Y.Z version expected`);
  }
}

function fail(message) {
  console.error(`version: ${message}`);
  process.exit(1);
}

const [command, ...args] = process.argv.slice(2);
if (command === "current") {
  console.log(common());
} else if (command === "check") {
  const version = common();
  const tagIndex = args.indexOf("--tag");
  if (tagIndex >= 0) {
    const tag = args[tagIndex + 1] ?? fail("--tag needs a tag name");
    if (tag.replace(/^v/, "") !== version) fail(`tag ${tag} does not match the code's version, ${version}`);
  }
  console.log(`version ${version}: all places agree${tagIndex >= 0 ? ", and so does the tag" : ""}`);
} else if (command === "bump") {
  const target = next(common(), args[0]);
  for (const place of places) place.set(target);
  if (common() !== target) fail("the new version was not written everywhere");
  console.log(target);
} else {
  fail("expected command: check [--tag TAG], current or bump <patch|fix|minor|major|X.Y.Z>");
}
