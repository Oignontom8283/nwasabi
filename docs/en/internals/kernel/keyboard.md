---
title: "Keyboard and events"
description: "The state of the keys, the numbering of events by shift and alpha plane, long-press repeat and the table of event texts."
---

# Keyboard and events

::: tip In short
There are two ways to read the keyboard: the **state** ("which keys are held down?") and the **events** ("what has just been typed?"). Events take `shift` and `alpha` into account.
:::


Two views of the keyboard exist side by side, as in the EADK: the **state** (`eadk_keyboard_scan`, `pop_state`) and the **events** (`eadk_event_get`).

## The state

`Keyboard::state()` is a `u64`: the bit `Key::bit()` of a key is 1 when it is held down. The 46 keys (`KEY_NAMES`) have the numbers of the public EADK API (`eadk_key_*`), starting from 0, in this order: `left`, `up`, `down`, `right`, `ok`, `back`, `home`, `on_off`, `shift`, `alpha`, `xnt`, `var`, `toolbox`, `backspace`, `exp`, `ln`, `log`, `imaginary`, `comma`, `power`, `sine`,
`cosine`, `tangent`, `pi`, `sqrt`, `square`, `seven`, `eight`, `nine`, `left_parenthesis`, `right_parenthesis`, `four`, `five`, `six`, `multiplication`, `division`, `one`, `two`, `three`, `plus`, `minus`, `zero`, `dot`, `ee`, `ans`, `exe`.
`set_state` replaces the state without producing an event; `press` and `release` do both.

## The events

An event is a number. The keyboard has 9 rows of 6 keys = **54** events per "plane" (`EVENTS_PER_PLANE`); the plane depends on `shift` and `alpha`:

| Plane | Active modifiers | Event of a key `k` |
|---|---|---|
| 0 | none | `k` |
| 1 | `shift` | `k + 54` |
| 2 | `alpha` | `k + 108` |
| 3 | `shift` and `alpha` | `k + 162` |

The "nothing" event (the timeout has elapsed with no key) is `EVENT_NONE = 4 × 54 = 216`.

`press(key)` updates the modifiers **before** producing the event:

```mermaid
flowchart TD
  A(["press(key)"]) --> B{"Already held down?"}
  B -- yes --> Z0([nothing])
  B -- no --> C["mark the key in the state"]
  C --> D{"Home and<br/>HomeBehavior::ExitApp?"}
  D -- yes --> Z1(["exit_requested = true<br/>no event"])
  D -- no --> E{"Which key?"}
  E -- shift --> F["shift toggles"]
  E -- alpha --> G{"shift active?"}
  G -- yes --> H["alpha locked<br/>shift released"]
  G -- no --> I["alpha toggles<br/>(the lock drops)"]
  E -- other --> J["nothing more"]
  F --> K
  H --> K
  I --> K
  J --> K["plane = shift + 2 × alpha"]
  K --> L{"shift or alpha?"}
  L -- yes --> M["event = key number<br/>(plane 0)"]
  L -- no --> N["event = key + 54 × plane<br/>then shift released,<br/>alpha released unless locked"]
  M --> O["push_event(event)<br/>repeat is set on this event"]
  N --> O
```

To remember: a modifier applies to **one** key only; `shift` then `alpha` locks `alpha`; `Home` produces no event but makes the application quit at the next system call (with `HomeBehavior::Deliver`, the application receives it like the other keys).

The event queue keeps at most **64** pending events (`MAX_PENDING_EVENTS`): the real keyboard keeps only a limited number. `shiftAlphaStatus` (calls 26 and 28) reads and sets the modifiers:
`1` shift, `2` alpha, `4` locked alpha, 3 and 5 the combinations with shift.

## Repeat

The events of the **arrows**, of `back`, of `backspace`, and of the arrows with `shift` repeat as long as the key stays held down (`is_repeatable`, taken from the Epsilon 26.4.0 kernel). The first delay is
**299 ms**, the following ones **50 ms** (`REPEAT_FIRST_MS`, `REPEAT_NEXT_MS`). A new key stops the repeat of the previous one; so does releasing the repeating key. `Kernel::next_event(now)` returns the oldest
event in the queue, otherwise the repeat if its delay has elapsed, and counts the repeats in `repeat_count` (`long_press_counter`, call 55).

## Event text

`eadk_event_copy_text` (call 22) returns the text that an event inserts (`sin(`, `×`, digits, letters…). `event_text.rs` is a table of **216** entries indexed by the event number; `None`: undefined event, `Some("")`:
defined with no text; the character `U+0011` marks the cursor position after insertion (`sin(` then `)`). The values are those of Epsilon 26.4.0, identical on the three models. `is_defined` (call 24) tells whether an event
exists: all the entries of the table, plus the special events.

## Gestures and mapping files

The kernel only knows the **calculator's keys**. The link between the computer keyboard or touch gestures and these keys is in `keymap/` (a rules module) and in `@nwasabi/js` (`input.ts`,
`gestures.ts`: recognition of gestures as close as possible to the browser events). See the [`.nmk`](../../reference/formats/nmk.md) format.

## In the code

| Where | What |
|---|---|
| [`Key`](code:src/kernel/keyboard.rs#Key), [`KEY_NAMES`](code:src/kernel/keyboard.rs#KEY_NAMES) | the 46 keys and their names |
| [`Keyboard::press`](code:src/kernel/keyboard.rs#press), [`release`](code:src/kernel/keyboard.rs#release) | the `shift` and `alpha` logic |
| [`is_repeatable`](code:src/kernel/keyboard.rs#is_repeatable), [`REPEAT_FIRST_MS`](code:src/kernel/mod.rs#REPEAT_FIRST_MS) | repeat |
| [`next_event`](code:src/kernel/mod.rs#next_event) | queue first, repeat second |
| [`event_text.rs`](code:src/kernel/event_text.rs) | the table of 216 texts |
| [`keymap/`](code:src/keymap/mod.rs) | the computer keyboard → keys link (Rust side) |
| [`input.ts`](code:packages/js/src/input.ts), [`gestures.ts`](code:packages/js/src/gestures.ts), [`keymap.ts`](code:packages/js/src/keymap.ts) | the same, browser side |

## Why it is done this way

- **The `shift`/`alpha` logic is in the kernel**, not in the page: it is the application that sees it (through `event_get`), and a `.nrp` or a command-line test must reproduce it without any interface.
- **Repeat is generated on demand** (`next_event`), not by a timer: everything stays deterministic and thread-free; it depends only on `micros()`.
- **The computer's keys are not in the kernel**: the kernel only knows the calculator's keys. The keyboard/gesture mapping is a separate format ([`.nmk`](../../reference/formats/nmk.md)), read by `keymap/` (Rust) and `keymap.ts` (JavaScript), whose **parity** is tested.

## Making changes

- **An event that does not have the right number**: `press`, then the table [`event_text.rs`](code:src/kernel/event_text.rs).
- **Changing repeat**: [`is_repeatable`](code:src/kernel/keyboard.rs#is_repeatable) and the delay constants.
- **Modifying the `.nmk` format**: [`keymap/mod.rs`](code:src/keymap/mod.rs) **and** [`keymap.ts`](code:packages/js/src/keymap.ts) **and** the [specification](../../reference/formats/nmk.md); the test [`keymap.mjs`](code:tests/wasm/keymap.mjs) compares the two implementations.
