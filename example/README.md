# example

A small web page that shows how to embed nwasabi in a site: `index.html` is a single
file, with no build tool. It loads the nwasabi WebAssembly module, reads a `.nwa` file
chosen by the user and draws its screen in a canvas.

To try it, from any folder of the repository:

```
just example-serve
```

This builds the module, copies `@nwasabi/js` (the `js/` folder) and `nwasabi.wasm` next to the page, then serves the folder
at http://localhost:8000/. (A WebAssembly module does not load from `file://`, so a server
is needed.) Any static file server works: if you prefer your own, run
`just example` then serve the `example/` folder (note that Python's `-d example` is relative to the
current folder: from `example/` itself, it is simply `python3 -m http.server 8000`).
A server that does not give `nwasabi.wasm` the `application/wasm` type also works:
`@nwasabi/js` then reloads the module without streaming compilation.

To embed it elsewhere, just copy `index.html`, the `js/` folder and `nwasabi.wasm` to
your server. All the available commands (files, memory, settings…) are those of the
`help` command of the session protocol: see `src/session/mod.rs`.

This folder contains only the demo, no tests.
