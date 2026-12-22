# @nwasabi/wasm

The WebAssembly module of [nwasabi](https://github.com/Oignontom8283/nwasabi), an emulator
for NumWorks external apps (`.nwa`). It is used with
[`@nwasabi/js`](https://www.npmjs.com/package/@nwasabi/js), which knows how to talk to it.

```ts
import { Player } from "@nwasabi/js";
import { wasmUrl } from "@nwasabi/wasm";

const player = await Player.create(await fetch(wasmUrl));
```

`wasmUrl` is the URL of the `nwasabi.wasm` file, which bundlers (Vite, webpack...) copy into the
built site. The two packages are published together, at the same version.

Documentation: <https://nwasabi.org>. Source code and issue tracker: <https://github.com/Oignontom8283/nwasabi>.

## License

This module is the compiled nwasabi core: it has the same license, the [GNU Affero General Public License
version 3](./LICENSE) with an additional permission, the [linking exception](./LINKING-EXCEPTION). An
application that uses the module through its public interface (for example with `@nwasabi/js`) may have any license
of its choice; a modified version of the core stays under AGPL-3.0, including when used over a network.

In case of doubt, the texts of [LICENSE](./LICENSE) and [LINKING-EXCEPTION](./LINKING-EXCEPTION) are authoritative.
