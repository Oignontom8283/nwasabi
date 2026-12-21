# Graphic assets

| File | Origin | License |
| --- | --- | --- |
| `logo/logo.svg`, `logo/logo-bordered.svg` | Created for nwasabi | Those of the repository (AGPL-3.0) |
| `icons/floppy.svg` | Created for nwasabi | Those of the repository (AGPL-3.0) |
| `icons/github.svg` | Octicons `mark-github` (1) | MIT |
| All the other files in `icons/` (including `burger`, `home`, `back` and `power`, also read to draw the calculator keys) | Created for nwasabi (line drawing, 24 × 24) | Those of the repository (AGPL-3.0) |

1. [Octicons](https://github.com/primer/octicons), by GitHub, under the MIT license. The original file only received the `fill="currentColor"` attribute, so it takes the text color. "GitHub" and its logo are trademarks of GitHub, Inc.: the icon is only used to link to the repository.

The icons are loaded by the web interface (`web/src/components/Icon.vue`), which reads them from `icons/`; the logo is read by `Logo.vue` and the emulator page (tab icon), and both logos by the documentation (copied by `just docs-emulator`).
