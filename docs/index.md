---
layout: false
title: Nwasabi
titleTemplate: false
description: "NumWorks emulator for .nwa apps"
# The bare address of the site sends to the browser's language if the site has it, otherwise to English (the first in the list),
# like the emulator. To be completed when a language is added. The emulator parameters (`?nwa=…`) are handled before,
# by the common script of config.mjs.
head:
  - - script
    - {}
    - '(() => { const langs = ["en", "fr"]; const wanted = (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => langs.includes(l)) ?? langs[0]; location.replace(`./${wanted}/` + location.hash); })()'
---

[English](./en/) · [Français](./fr/)
