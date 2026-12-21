---
title: ".nmk format (key mapping)"
description: "Specification of the .nmk format: bindings from the computer keyboard, key chords and touch gestures to the calculator keys."
---

# `.nmk` mapping files

An **NMK** file (*Nwasabi Mapping Key*) describes how inputs from the computer or the touch screen
become calculator keys: `W`, `A`, `S`, `D` for the arrows of a game, a swipe
to the right for the right arrow, a long press or two fingers for another key...

It is JSON, extension `.nmk`. It is loaded by the web emulator (`?nmk=...`, an address or a JSON document written in the URL), by the `nwasabi`
server (`--nmk`) and by the `nwasabi-cli` tool (`--nmk`), and it can be used from `@nwasabi/js`.

## Loading a mapping

| Where | How |
|---|---|
| Web emulator | `.../emulator/?nmk=https://example.org/game.nmk`: the address can be relative or absolute; another site must allow reading (CORS), as for `?nwa=`. The "Keys" tab shows the mapping in effect and lets you open a file or go back to the default. |
| `nwasabi` server | `nwasabi --nwa game.nwa --nmk game.nmk`: the file is checked at startup (the server refuses to start if it is invalid) then given to the page. |
| `nwasabi-cli` | `nwasabi-cli run game.nwa --nmk game.nmk --press KeyW`: `--press` then accepts a computer key (`KeyW`, `key:e`). `nwasabi-cli keys --nmk game.nmk` prints the full mapping, `--json` for output readable by a program. |
| `@nwasabi/js` | `player.setKeyMap(KeyMap.parse(text))`; see the package README. |

An invalid file is rejected with the location of the error (`touch.rules[0].while_held : réservé à long_press`).

## Example

```json
{
  "nmk": 1,
  "name": "Platformer",
  "keyboard": {
    "KeyW": "up",
    "KeyA": "left",
    "KeyS": "down",
    "KeyD": "right",
    "Space": "ok",
    "KeyQ": ["shift", "alpha"],
    "key:e": null
  },
  "touch": {
    "long_press_ms": 400,
    "rules": [
      { "gesture": "long_press", "key": "ok", "while_held": true },
      { "gesture": "tap", "fingers": 2, "key": "back" }
    ]
  }
}
```

## Fields

| Field | Role |
|---|---|
| `nmk` | **Mandatory.** Format version: `1`. |
| `name` | Name of the mapping (shown in the interface). |
| `extends` | `"default"` (default): the file completes the default bindings; `"none"`: it starts from nothing. |
| `keyboard` | Bindings of the computer keyboard. |
| `touch` | Settings and rules for touch gestures. |

Unknown fields are rejected: a typo shows up right away.

## `keyboard`

Each key designates a computer key; each value is:

- the name of a calculator key (`"up"`, `"ok"`, `"left_parenthesis"`... the list given by
  `nwasabi-cli keys`);
- a list of names: the keys are pressed **together** (`["shift", "alpha"]`);
- `null`: removes the default binding of this key.

A key is written in two ways:

| Form | Example | Meaning |
|---|---|---|
| `Code` | `"KeyW"`, `"ArrowUp"`, `"Digit1"`, `"Space"` | physical position of the key (`KeyboardEvent.code`): `KeyW` is at the same place on an AZERTY or a QWERTY keyboard. Preferred for games. |
| `key:Value` | `"key:e"`, `"key:+"`, `"key:Enter"` | character produced (`KeyboardEvent.key`), depending on the keyboard layout. |

If a key matches both a binding by code and a binding by value, the **code** wins.
Several computer keys can target the same calculator key: it stays pressed
as long as one of them is held.

## `touch`

Settings (all optional):

| Field | Default | Role |
|---|---|---|
| `swipe_distance` | `40` | minimum distance of a swipe, in pixels |
| `long_press_ms` | `500` | duration of a long press |
| `double_tap_ms` | `300` | maximum delay between the two taps of a double tap |
| `press_ms` | `80` | time the key stays pressed for a one-shot gesture |

`rules` is a list of rules `{ "gesture", "fingers", "key", "while_held" }`:

- `gesture`: `tap`, `double_tap`, `long_press`, `swipe_left`, `swipe_right`, `swipe_up`, `swipe_down`, `u_turn`;
- `fingers`: number of fingers, from 1 to 3 (default 1);
- `key`: as for the keyboard (name, list, or `null` to remove a default rule);
- `while_held`: only for `long_press`; the key stays pressed as long as the finger stays down.

The `u_turn` gesture is a curve of the finger that turns by half a circle, in one direction or
the other, like a "U" or a "C" drawn in one stroke. The finger must turn by at least 150 degrees
and at most 280, always to the same side, over a length of at least one and a half times `swipe_distance`.
A quarter circle, a straight line, a zigzag or a full circle are not one.

By default, with one finger:

| Gesture | Key |
|---|---|
| finger tap | `ok` |
| U-turn | `back` |
| swipe left, right, up, down | the matching arrow |

A mouse click is never a tap, a double tap or a long press: you click on the screen to give it focus. Drawn gestures (swipe, U-turn) also work with the mouse.

A rule of the file replaces the default rule with the same `gesture` and the same `fingers`; `"key": null` removes it.
