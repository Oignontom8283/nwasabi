---
layout: home
title: "Nwasabi"
description: "NumWorks emulator for .nwa apps, in Rust and WebAssembly: emulated Cortex-M7 processor, debugger (GDB, C, C++, Rust), local server and JavaScript library."

hero:
  name: Nwasabi
  text: NumWorks emulator for .nwa apps
  image:
    src: /logo.svg
    alt: Nwasabi logo
  tagline: Run your external apps (.nwa) in the browser, on an ARM processor emulated in Rust and WebAssembly.
  actions:
    - theme: brand
      text: Try the emulator
      link: /emulator/?lang=en
      target: _self
    - theme: alt
      text: Guide
      link: /en/guide/
    - theme: alt
      text: Source code
      link: https://github.com/Oignontom8283/nwasabi
features:
  - title: In the browser or locally
    details: The web emulator, a local server that reloads the app on every build, a command line for scripts and a JavaScript library.
    link: /en/guide/
  - title: A real debugger
    details: Breakpoints, exact call stack, variables, C expressions, going back in time and GDB, for C, C++ and Rust.
    link: /en/guide/debug-c-cpp-rust
  - title: Understood end to end
    details: A Cortex-M7 processor (Thumb-2, DSP, FPv5), a linker rebuilt like the official tool and a simulated kernel, explained for whoever wants to read about them.
    link: /en/internals/
---
