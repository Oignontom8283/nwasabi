[🇫🇷 FR](CONTRIBUTING.fr.md) · **🇬🇧 EN**

# Contributing to Nwasabi

Thanks for wanting to help! Reporting a bug, suggesting an idea, fixing a typo in the documentation: it all counts. This
guide explains how the project is organized, how to test it, and the rules to follow so a contribution can be accepted
without needless back-and-forth.

Discussions follow the [code of conduct](CODE_OF_CONDUCT.md). Security issues are not reported in an issue: see the
[security policy](SECURITY.md).

## Before you start

- **A bug**: open an issue with the "Bug" form. The most useful part is how to reproduce it: the `.nwa` (or a link to
  it), what you did, what you expected. If the app behaves differently on a real calculator, say so.
- **An idea or a significant change**: open an issue first to discuss it. It avoids writing a lot of code in a direction
  the project will not take.
- **A small fix** (typo, link, missing test): a pull request directly is enough.

What is emulated, and what deliberately is not, is described in
[Compatibility and limits](https://nwasabi.org/en/reference/compatibility): read it before reporting a missing feature.

## The project at a glance

```mermaid
flowchart TB
    subgraph rust ["nwasabi crate (src/)"]
        cpu["cpu/: the processor"]
        memory["memory/, device/: memory and device"]
        kernel["kernel/: the simulated system"]
        link["link/, elf/: linker"]
        session["session/, emulator/: the driven emulation"]
        hosts["server/, cli/, gdb/, wasm.rs: the hosts"]
    end
    rust --> wasm["packages/wasm: the WebAssembly module"]
    wasm --> js["packages/js: the JavaScript library"]
    js --> web["web/: the emulator (Vue)"]
    web --> docs["docs/: the site (VitePress), which embeds the emulator"]
```

| Folder | Contents |
|---|---|
| `src/` | the Rust core and its native hosts (server, CLI, GDB) |
| `packages/wasm/`, `packages/js/` | the npm packages `@nwasabi/wasm` and `@nwasabi/js` |
| `web/` | the web emulator, in Vue 3 and TypeScript |
| `docs/` | the documentation, published on [nwasabi.org](https://nwasabi.org): one folder per language (`docs/fr/`, `docs/en/`) |
| `tests/` | the tests of the core and hosts, and their references (`tests/golden/`) |
| `tools/` | the repository's tools: font, version management… |

The internals (processor, memory, system, linker, verification) are explained in the
[How it works](https://nwasabi.org/en/internals/) part of the documentation. It is the best starting point before
changing the core.

## Setting up your machine

You need:

- **Rust** 1.88 or later (2024 edition), with the WebAssembly target: `rustup target add wasm32-unknown-unknown`;
- **Node.js 22** and npm;
- [**just**](https://github.com/casey/just), which gathers all the project's commands;
- for some GDB tests, `gdb-multiarch` (they are skipped if it is missing).

The `just` recipes are written for a Unix shell: on Windows, use WSL.

```sh
git clone https://github.com/Oignontom8283/nwasabi.git
cd nwasabi
npm install
just ci
```

If `just ci` passes, you are all set.

## Useful commands

The most useful ones are below; every project command, with its explanation, is in the [`justfile`](../justfile)
(`just --list` shows them).

| Command | What it does |
|---|---|
| `just serve --nwa app.nwa` | runs the local server with an app |
| `just emulator` | runs the emulator alone, with hot reload of the interface |
| `just cli run app.nwa --json` | runs the command-line tool |
| `just docs` | runs the documentation site locally |
| `just fmt` | formats the Rust code |
| `just clippy` | clippy on all targets and features, warnings denied |
| `just test` | the native tests |
| `just test-wasm` | the same checks, on the WebAssembly module in Node.js |
| `just test-web` | the interface tests (vitest, simulated DOM) |
| `just ci` | **the quick sequence to run before every pull request** |
| `just check-all` | check everything, including builds, the site and the npm packages: slow |

### The app corpus

Some tests run on a **corpus of third-party `.nwa` apps**, which is not in the repository (their licenses do not always
allow it). Without it, these tests are skipped with a message, and the rest passes normally.

If you have your own collection of `.nwa` files, put it in `local/nwa/` (ignored by git) or point to it with
`just test-corpus path/to/folder`. `NWASABI_REQUIRE_CORPUS=1` makes these tests mandatory.

### References

Some tests compare their output to a **recorded reference** in `tests/golden/`: screens, protocol transcripts, error
texts, disassembly. If your change intentionally modifies an output, update the reference
(`INSTA_UPDATE=always cargo test --test <name>` for `.snap` files, `cd web && npx vitest run -u` for the interface), then
**review the reference diff**: it is what shows what changed.

## Code rules

- **Accuracy.** The processor must behave exactly like a Cortex-M7: an added or fixed instruction comes with a test, and
  if possible a comparison with QEMU (see [verification](https://nwasabi.org/en/internals/verification/)).
- **Determinism.** The same run must give the same bytes, every time, natively as in WebAssembly. No real clock,
  randomness or non-deterministic iteration order in the core.
- **No panic on input.** A malformed `.nwa` or JSON file, an app doing anything at all: the core returns a clear error, it
  does not crash.
- **The core does not depend on its host.** Anything touching the network, files or the terminal stays in the hosts
  (`server/`, `cli/`, `wasm.rs`) and behind their features.
- **clippy and rustfmt** pass without warnings (`just clippy`, `just fmt`).
- **No copied code** from a project with an incompatible license, especially the calculator's official system: public
  documentation and observing the behavior are enough.
- **Interface tests without a browser**: vitest with a simulated DOM, fast. No Playwright and no end-to-end tests in a
  real browser.

Code, comments and program messages (errors, command-line and server output) are in English. Text shown in the web page
comes from its language files (`web/src/locales/`): a new text goes into every language.

## Documentation

Any visible change (an option, a format, a behavior) updates the documentation in `docs/` in the same pull request. It
follows a few rules:

- **in French and in English** (`docs/fr/`, `docs/en/`, same files and same headings), in simple words: explain what
  concretely happens before giving the technical term;
- **numbers in base 10**, with readable units (KiB, MiB), except when hexadecimal is the topic (an address, a register);
- **never describe the interface** (buttons, menus, layout): it changes too often. The documentation describes formats,
  mechanisms and architecture;
- links to the code use `code:path/to/file`, which the site turns into a link to the repository.

`just docs` shows the site locally while writing; `just check-all` checks that it builds without dead links.

## Commits and branches

**Commit messages** are in English, in the form `type(scope): subject`, in the present tense and lowercase:

```text
feat(cpu): add the SMLAD instruction
fix(server): reload the page when the .nwa is replaced
docs(guide): explain --gdb-headless
```

Common types: `feat`, `fix`, `perf`, `refactor`, `test`, `docs`, `build`, `ci`, `chore`.

- A change with **several commits** goes on a branch, merged with `--no-ff` and a `merge(branch-name): …` message. A
  single-commit change does not need a branch.
- The **history must be clean**: each commit makes sense and builds. Before opening a pull request, rewrite your work
  commits ("wip", "fix typo", "oops") with `git rebase -i`.
- **No AI co-author** in commits (`Co-Authored-By` from an assistant or agent).

## Opening a pull request

1. Start from the up-to-date main branch.
2. Make your change, with its tests and documentation.
3. Run `just ci`: it must pass.
4. Open the pull request and fill in the template: **what changes and why**, written by you.

Continuous integration runs the checks again (clippy, formatting, versions, native, WebAssembly and web tests): the pull
request can only be merged if they pass.

## Versions and releases

The version number is the same for the crate, the npm packages and the documentation examples; `just version-check`
checks it. Releases are made by the maintainer:

1. `just version <patch|minor|major> ["commit message"]` bumps the version everywhere, updates the references that
   contain it, and creates the commit (no tag, no push).
2. Once the commit is pushed, a **GitHub release is written by hand**, with a `vX.Y.Z` tag equal to the version: its
   description serves as the changelog.
3. Publishing it triggers the rest: tag check, full checks, binaries for each system, files attached to the release,
   publication on crates.io and npm, deployment of the site.

## AI in your contributions

Given the size and complexity of the project, AI is allowed, and used, for its development. These rules only apply to
this repository:

- You are **the author** of your contribution, and the only one accountable for it: not an AI agent.
- You **do not have to say** whether you used AI or not, neither in your commits nor in your pull requests.
- **Review** what was generated, check that it works and that the tests and clippy pass. AI is good technically;
  usability and the right level of abstraction are your job.
- **No AI co-author** in commits, and a clean history, not a tangle of branches: rewrite it if needed (AI is very good at
  that when asked).
- AI may write the description of the **technical changes** in a pull request, but please write **the body of the pull
  request yourself**: what you set out to do and why.
- Give your AI the instructions below as requirements.

## Instructions for AI agents

If you use an AI, give it this section as **requirements**, along with the rest of this guide.

To the agent:

1. Read this guide in full, and the pages of `docs/fr/internals/` related to the part you are changing, **before**
   writing code.
2. Do not commit or push anything unless the person asked you to. **Never add a `Co-Authored-By` line**, nor any mention
   of AI in commits.
3. Follow the commit format (`type(scope): subject`, in English) and keep a clean history: few commits, each one
   meaningful.
4. After each change, run `just ci` and fix what fails. Never disable a test, a clippy warning or a check to make the
   suite pass. Do not update a reference in `tests/golden/` without explaining to the person why the output changed.
5. Write a test for every fixed bug and every added behavior.
6. Do no more than what is asked: no extra refactoring, dependency or file without agreement.
7. Code, comments and messages are in **English**; the documentation is in **French and English** and follows the rules
   above (base 10, simple words, **never describe the interface**).
8. Do not add tests that launch a browser.
9. Do not copy code from another project without checking that its license allows it, and never from the calculator's
   official system.
10. When you are unsure how the real processor or calculator behaves, say so instead of guessing.

## License of contributions

By submitting a contribution, you agree that it is published under the license of the part of the repository it
changes: AGPL-3.0 with the linking exception for the core and `@nwasabi/wasm`, MIT or Apache-2.0 at your option for
`@nwasabi/js` and the Nwasabi Pixels font (see the [README](../README.md#license)).
