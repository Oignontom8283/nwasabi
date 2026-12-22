/**
 * URL of the nwasabi WebAssembly module, to pass to `Nwasabi.load` or `Player.create` from
 * `@nwasabi/js` (for example `fetch(wasmUrl)`). Bundlers (Vite, webpack...) recognize this
 * syntax and copy the file into the built site.
 */
export const wasmUrl: URL = new URL("../nwasabi.wasm", import.meta.url);

export default wasmUrl;
