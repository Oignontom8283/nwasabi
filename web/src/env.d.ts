// What Vite brings to the code and that TypeScript cannot guess.

/// <reference types="vite/client" />

/** Text of the "i" window, set at build time (`NWASABI_INFO`, see `vite.config.ts`); empty without text. */
declare const __NWASABI_INFO__: string;
declare const __NWASABI_INFO_TITLE__: string;
/** The version of Nwasabi (that of `web/package.json`, set at build time). */
declare const __NWASABI_VERSION__: string;

/** The built WebAssembly module (alias of `vite.config.ts`). */
declare module "nwasabi.wasm?url" {
  const url: string;
  export default url;
}

declare module "*.vue" {
  import type { DefineComponent } from "vue";
  const component: DefineComponent<object, object, unknown>;
  export default component;
}
