---
layout: false
title: Nwasabi
titleTemplate: false
description: "NumWorks emulator for .nwa apps"
# L'adresse nue du site envoie vers la langue du navigateur si le site l'a, sinon vers l'anglais (la première de la liste),
# comme l'émulateur. À compléter quand une langue s'ajoute. Les paramètres de l'émulateur (`?nwa=…`) sont traités avant,
# par le script commun de config.mjs.
head:
  - - script
    - {}
    - '(() => { const langs = ["en", "fr"]; const wanted = (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => langs.includes(l)) ?? langs[0]; location.replace(`./${wanted}/` + location.hash); })()'
---

[English](./en/) · [Français](./fr/)
