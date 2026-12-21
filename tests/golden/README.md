# tests/golden

Reference results ("golden") used by the tests: screenshots, memory checksums, JSON outputs.
They are produced by the native version of nwasabi, then compared to those of the WebAssembly
version (see `tests/wasm/`).

## Files

- `link_images.tsv`: for each corpus application, the size and checksum (CRC-32) of the
  image produced by the linker, and its main addresses. Used by
  `tests/link_corpus.rs`. As the corpus is not distributed with the repository, this test runs with
  `just test-corpus <folder>`; `just update-golden <folder>` regenerates the file after an
  intended change.

- `protocol.snap`: a complete transcript of the session protocol (each command, with its exact reply) on
  the `debugme` test application. Used by `tests/protocol_golden.rs`.
- `gdb.snap`: a recorded GDB session (packets sent, replies). Used by `tests/gdb_golden.rs`.
- `disasm.snap`: the disassembler over the whole Thumb encoding space, summarized by a CRC-32 per slice. Used by
  `tests/disasm_golden.rs`.
- `errors.snap`: the message of each variant of the library errors. Used by `tests/error_texts_golden.rs`.

The `.snap` files are managed by the `insta` library: if a reply changes, the test shows the difference.
After an intended change, `INSTA_UPDATE=always cargo test --test <name>` rewrites the file.

These results were checked against the GNU linker (`arm-none-eabi-ld`) with the same link
script: the images are identical byte for byte, apart from the merging of character strings
(nwasabi does not merge identical strings, which has no effect on how the application runs).
