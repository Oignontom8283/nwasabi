# @nwasabi/wasm

Le module WebAssembly de [nwasabi](https://github.com/Oignontom8283/nwasabi), un émulateur
d'applications externes NumWorks (`.nwa`). Il s'utilise avec
[`@nwasabi/js`](https://www.npmjs.com/package/@nwasabi/js), qui sait lui parler.

```ts
import { Player } from "@nwasabi/js";
import { wasmUrl } from "@nwasabi/wasm";

const player = await Player.create(await fetch(wasmUrl));
```

`wasmUrl` est l'adresse du fichier `nwasabi.wasm`, que les bundlers (Vite, webpack…) copient dans le
site construit. Les deux paquets sont publiés ensemble, à la même version.

Documentation : <https://nwasabi.org>. Code source et suivi des problèmes : <https://github.com/Oignontom8283/nwasabi>.

## Licence

Ce module est le cœur de nwasabi compilé : il a la même licence que lui, la [GNU Affero General Public License
version 3](./LICENSE) avec une permission supplémentaire, l'[exception de liaison](./LINKING-EXCEPTION). Une
application qui se sert du module par son interface publique (par exemple avec `@nwasabi/js`) peut avoir la licence
de son choix ; une version modifiée du cœur reste sous AGPL-3.0, y compris quand elle est utilisée à travers un réseau.

En cas de doute, ce sont les textes de [LICENSE](./LICENSE) et de [LINKING-EXCEPTION](./LINKING-EXCEPTION) qui font foi.
