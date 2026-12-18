---
layout: false
title: Nwasabi
titleTemplate: false
description: "Émulateur d'applications externes NumWorks (.nwa) en Rust et WebAssembly"
# L'adresse nue du site envoie vers la langue du navigateur parmi celles du site (le français sinon). À compléter quand une
# langue s'ajoute ; mettre `"en"` en premier quand la doc anglaise sera écrite, pour en faire le choix par défaut. Les paramètres de l'émulateur (`?nwa=…`) sont
# traités avant, par le script commun de config.mjs.
head:
  - - script
    - {}
    - '(() => { const langs = ["fr", "en"]; const wanted = (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => langs.includes(l)) ?? langs[0]; location.replace(`./${wanted}/` + location.hash); })()'
---

[Documentation de Nwasabi](./fr/)
