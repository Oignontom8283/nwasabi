//! NMK mapping files: from the computer keyboard and touch gestures to the calculator
//! keys. The format is described in `docs/fr/reference/formats/nmk.md`.
//!
//! This module reads and validates a file and answers "which calculator key for this computer
//! key?". Gesture recognition itself is done in `@nwasabi/js`, as close as possible to
//! the browser events; here we only keep the rules.

use std::collections::BTreeMap;
use std::fmt;

use thiserror::Error;

use crate::json::{self, Value, ValueExt};
use crate::kernel::keyboard::Key;

/// Version of the format that this module can read.
pub const VERSION: u64 = 1;

/// The default mapping (the one that a file completes with `"extends": "default"`).
pub const DEFAULT_SOURCE: &str = include_str!("default.nmk");

/// A computer key: its position (`KeyboardEvent.code`) or the character produced (`KeyboardEvent.key`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum HostKey {
    Code(String),
    Key(String),
}

impl HostKey {
    /// Reads `KeyW` (code) or `key:e` (character).
    pub fn parse(text: &str) -> Result<HostKey, String> {
        match text.split_once(':') {
            Some(("key", value)) if !value.is_empty() && value.chars().count() <= 32 => {
                Ok(HostKey::Key(value.to_owned()))
            }
            Some(("key", _)) => Err("empty or too long value after `key:`".into()),
            Some((prefix, _)) => Err(format!("unknown prefix `{prefix}:` (only `key:` exists)")),
            None if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric()) => {
                Ok(HostKey::Code(text.to_owned()))
            }
            None => Err("a key code is written with letters and digits (KeyW, Digit1...)".into()),
        }
    }
}

impl fmt::Display for HostKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostKey::Code(code) => f.write_str(code),
            HostKey::Key(key) => write!(f, "key:{key}"),
        }
    }
}

/// Calculator keys pressed together.
pub type Chord = Vec<Key>;

/// A touch gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gesture {
    Tap,
    DoubleTap,
    LongPress,
    SwipeLeft,
    SwipeRight,
    SwipeUp,
    SwipeDown,
    /// A half turn: a curve of the finger that turns through half of a circle.
    UTurn,
}

const GESTURE_NAMES: [(&str, Gesture); 8] = [
    ("tap", Gesture::Tap),
    ("double_tap", Gesture::DoubleTap),
    ("long_press", Gesture::LongPress),
    ("swipe_left", Gesture::SwipeLeft),
    ("swipe_right", Gesture::SwipeRight),
    ("swipe_up", Gesture::SwipeUp),
    ("swipe_down", Gesture::SwipeDown),
    ("u_turn", Gesture::UTurn),
];

impl Gesture {
    pub fn name(self) -> &'static str {
        GESTURE_NAMES
            .iter()
            .find(|(_, g)| *g == self)
            .map_or("?", |(n, _)| n)
    }

    pub fn from_name(name: &str) -> Option<Gesture> {
        GESTURE_NAMES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, g)| *g)
    }
}

/// A touch rule: this gesture, with this number of fingers, presses these keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TouchRule {
    pub gesture: Gesture,
    pub fingers: u8,
    pub keys: Chord,
    /// Long press only: the key stays pressed as long as the finger stays down.
    pub while_held: bool,
}

/// Gesture recognition settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchSettings {
    pub swipe_distance: u32,
    pub long_press_ms: u32,
    pub double_tap_ms: u32,
    pub press_ms: u32,
}

impl Default for TouchSettings {
    fn default() -> Self {
        TouchSettings {
            swipe_distance: 40,
            long_press_ms: 500,
            double_tap_ms: 300,
            press_ms: 80,
        }
    }
}

/// Read error: the place in the file (`keyboard.KeyW`, `touch.rules[1].gesture`) and the problem.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{}", located(.path, .message))]
pub struct NmkError {
    pub path: String,
    pub message: String,
}

/// The message of an [`NmkError`]: the place in the file, then the problem (without the place for a whole-file error).
fn located(path: &str, message: &str) -> String {
    if path.is_empty() {
        message.to_owned()
    } else {
        format!("{path}: {message}")
    }
}

fn error<T>(path: impl Into<String>, message: impl Into<String>) -> Result<T, NmkError> {
    Err(NmkError {
        path: path.into(),
        message: message.into(),
    })
}

/// A mapping that was read, completed with the default bindings if the file asks for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyMap {
    name: Option<String>,
    keyboard: BTreeMap<HostKey, Chord>,
    settings: TouchSettings,
    rules: Vec<TouchRule>,
}

/// The file as written, before being completed with the default.
struct Raw {
    name: Option<String>,
    extends_default: bool,
    keyboard: Vec<(HostKey, Option<Chord>)>,
    settings: [Option<u32>; 4],
    rules: Vec<(Gesture, u8, Option<Chord>, bool)>,
}

impl KeyMap {
    /// Reads an NMK file.
    pub fn parse(text: &str) -> Result<KeyMap, NmkError> {
        let raw = parse_raw(text)?;
        let base = if raw.extends_default {
            Some(Self::default_map())
        } else {
            None
        };
        Ok(build(raw, base))
    }

    /// The default mapping.
    pub fn default_map() -> KeyMap {
        // The default completes nothing: it is read without going through `extends`.
        let raw = parse_raw(DEFAULT_SOURCE).expect("default.nmk is valid");
        build(raw, None)
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The keyboard bindings, sorted.
    pub fn keyboard(&self) -> impl Iterator<Item = (&HostKey, &[Key])> {
        self.keyboard.iter().map(|(k, v)| (k, v.as_slice()))
    }

    pub fn rules(&self) -> &[TouchRule] {
        &self.rules
    }

    pub fn settings(&self) -> TouchSettings {
        self.settings
    }

    /// Calculator keys for a computer key; the position (`code`) takes precedence over the
    /// character (`key`).
    pub fn resolve(&self, code: &str, key: &str) -> Option<&[Key]> {
        self.keyboard
            .get(&HostKey::Code(code.to_owned()))
            .or_else(|| self.keyboard.get(&HostKey::Key(key.to_owned())))
            .map(Vec::as_slice)
    }

    /// The full mapping as JSON (after merging with the default), as the tools display it and as the
    /// tests compare it from one implementation to another.
    pub fn to_json(&self) -> Value {
        let names = |chord: &[Key]| -> Value {
            chord
                .iter()
                .map(|k| Value::from(k.name()))
                .collect::<Vec<_>>()
                .into()
        };
        let mut keyboard = Value::object();
        for (host, chord) in self.keyboard() {
            keyboard.set(&host.to_string(), names(chord));
        }
        let rules: Vec<Value> = self
            .rules
            .iter()
            .map(|r| {
                Value::object()
                    .with("gesture", r.gesture.name())
                    .with("fingers", r.fingers)
                    .with("key", names(&r.keys))
                    .with("while_held", r.while_held)
            })
            .collect();
        let touch = Value::object()
            .with("swipe_distance", self.settings.swipe_distance)
            .with("long_press_ms", self.settings.long_press_ms)
            .with("double_tap_ms", self.settings.double_tap_ms)
            .with("press_ms", self.settings.press_ms)
            .with("rules", rules);
        Value::object()
            .with("name", self.name.clone().map_or(Value::Null, Value::from))
            .with("keyboard", keyboard)
            .with("touch", touch)
    }

    /// Like [`KeyMap::resolve`], with a name given on the command line: `KeyW` or `key:e`.
    pub fn resolve_named(&self, host: &str) -> Option<&[Key]> {
        self.keyboard
            .get(&HostKey::parse(host).ok()?)
            .map(Vec::as_slice)
    }
}

fn build(raw: Raw, base: Option<KeyMap>) -> KeyMap {
    let mut map = base.unwrap_or(KeyMap {
        name: None,
        keyboard: BTreeMap::new(),
        settings: TouchSettings::default(),
        rules: Vec::new(),
    });
    map.name = raw.name;
    for (host, chord) in raw.keyboard {
        match chord {
            Some(chord) => map.keyboard.insert(host, chord),
            None => map.keyboard.remove(&host),
        };
    }
    let [swipe, long, double, press] = raw.settings;
    map.settings.swipe_distance = swipe.unwrap_or(map.settings.swipe_distance);
    map.settings.long_press_ms = long.unwrap_or(map.settings.long_press_ms);
    map.settings.double_tap_ms = double.unwrap_or(map.settings.double_tap_ms);
    map.settings.press_ms = press.unwrap_or(map.settings.press_ms);
    for (gesture, fingers, chord, while_held) in raw.rules {
        map.rules
            .retain(|r| !(r.gesture == gesture && r.fingers == fingers));
        if let Some(keys) = chord {
            map.rules.push(TouchRule {
                gesture,
                fingers,
                keys,
                while_held,
            });
        }
    }
    map
}

fn parse_raw(text: &str) -> Result<Raw, NmkError> {
    let root = match json::parse(text) {
        Ok(v) => v,
        Err(e) => return error("", format!("invalid JSON: {e}")),
    };
    let Some(root) = root.as_object() else {
        return error("", "the file must be a JSON object");
    };
    allow_only(root, "", &["nmk", "name", "extends", "keyboard", "touch"])?;

    match root.get("nmk") {
        None => return error("nmk", "format version required (\"nmk\": 1)"),
        Some(v) if v.as_u64() == Some(VERSION) => {}
        Some(v) => {
            return error(
                "nmk",
                format!("version {v} is not supported (only {VERSION} is)"),
            );
        }
    }
    let name = match root.get("name") {
        None => None,
        Some(Value::String(s)) if s.chars().count() <= 100 => Some(s.clone()),
        Some(_) => return error("name", "a string of at most 100 characters is expected"),
    };
    let extends_default = match root.get("extends").map(|v| v.as_str()) {
        None | Some(Some("default")) => true,
        Some(Some("none")) => false,
        Some(_) => return error("extends", "`default` or `none` is expected"),
    };

    let mut keyboard = Vec::new();
    if let Some(section) = root.get("keyboard") {
        let Some(section) = section.as_object() else {
            return error("keyboard", "an object is expected");
        };
        for (id, value) in section {
            let path = format!("keyboard.{id}");
            let host = HostKey::parse(id).or_else(|m| error(&path, m))?;
            keyboard.push((host, parse_chord(value, &path, true)?));
        }
    }

    let mut settings = [None; 4];
    let mut rules = Vec::new();
    if let Some(section) = root.get("touch") {
        let Some(section) = section.as_object() else {
            return error("touch", "an object is expected");
        };
        allow_only(
            section,
            "touch",
            &[
                "swipe_distance",
                "long_press_ms",
                "double_tap_ms",
                "press_ms",
                "rules",
            ],
        )?;
        let limits = [
            ("swipe_distance", 5, 1000),
            ("long_press_ms", 50, 10_000),
            ("double_tap_ms", 50, 5_000),
            ("press_ms", 10, 5_000),
        ];
        for (slot, (field, min, max)) in settings.iter_mut().zip(limits) {
            if let Some(v) = section.get(field) {
                let path = format!("touch.{field}");
                match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                    Some(n) if (min..=max).contains(&n) => *slot = Some(n),
                    _ => return error(path, format!("an integer from {min} to {max} is expected")),
                }
            }
        }
        if let Some(list) = section.get("rules") {
            let Some(list) = list.as_array() else {
                return error("touch.rules", "a list is expected");
            };
            for (i, rule) in list.iter().enumerate() {
                let rule = parse_rule(rule, &format!("touch.rules[{i}]"))?;
                if rules
                    .iter()
                    .any(|r: &(Gesture, u8, Option<Chord>, bool)| r.0 == rule.0 && r.1 == rule.1)
                {
                    return error(
                        format!("touch.rules[{i}]"),
                        format!(
                            "duplicate rule for {} with {} finger(s)",
                            rule.0.name(),
                            rule.1
                        ),
                    );
                }
                rules.push(rule);
            }
        }
    }

    Ok(Raw {
        name,
        extends_default,
        keyboard,
        settings,
        rules,
    })
}

fn parse_rule(value: &Value, path: &str) -> Result<(Gesture, u8, Option<Chord>, bool), NmkError> {
    let Some(rule) = value.as_object() else {
        return error(path, "an object is expected");
    };
    allow_only(rule, path, &["gesture", "fingers", "key", "while_held"])?;
    let gesture = match rule.get("gesture").and_then(Value::as_str) {
        Some(name) => Gesture::from_name(name).map_or_else(
            || {
                error(
                    format!("{path}.gesture"),
                    format!("unknown gesture `{name}`"),
                )
            },
            Ok,
        )?,
        None => return error(format!("{path}.gesture"), "gesture required"),
    };
    let fingers = match rule.get("fingers") {
        None => 1,
        Some(v) => match v.as_u64() {
            Some(n @ 1..=3) => n as u8,
            _ => return error(format!("{path}.fingers"), "1, 2 or 3 is expected"),
        },
    };
    let Some(key) = rule.get("key") else {
        return error(
            format!("{path}.key"),
            "key required (null to remove the default rule)",
        );
    };
    let chord = parse_chord(key, &format!("{path}.key"), true)?;
    let while_held = match rule.get("while_held") {
        None => false,
        Some(Value::Bool(b)) => {
            if *b && gesture != Gesture::LongPress {
                return error(format!("{path}.while_held"), "reserved for long_press");
            }
            *b
        }
        Some(_) => return error(format!("{path}.while_held"), "true or false is expected"),
    };
    Ok((gesture, fingers, chord, while_held))
}

/// A key name, or a list of names; `null` if `allow_null`.
fn parse_chord(value: &Value, path: &str, allow_null: bool) -> Result<Option<Chord>, NmkError> {
    let key = |value: &Value| -> Result<Key, NmkError> {
        let Some(name) = value.as_str() else {
            return error(path, "a key name is expected");
        };
        Key::from_name(name).map_or_else(
            || error(path, format!("unknown calculator key `{name}`")),
            Ok,
        )
    };
    match value {
        Value::Null if allow_null => Ok(None),
        Value::Array(items) => {
            if items.is_empty() || items.len() > 4 {
                return error(path, "a chord has 1 to 4 keys");
            }
            let mut chord = Vec::new();
            for item in items {
                let k = key(item)?;
                if chord.contains(&k) {
                    return error(path, format!("key `{}` repeated", k.name()));
                }
                chord.push(k);
            }
            Ok(Some(chord))
        }
        other => Ok(Some(vec![key(other)?])),
    }
}

/// Rejects unknown fields (a typo must not pass silently).
fn allow_only(
    object: &serde_json::Map<String, Value>,
    path: &str,
    allowed: &[&str],
) -> Result<(), NmkError> {
    for field in object.keys() {
        if !allowed.contains(&field.as_str()) {
            let at = if path.is_empty() {
                field.clone()
            } else {
                format!("{path}.{field}")
            };
            return error(
                at,
                format!("unknown field (expected: {})", allowed.join(", ")),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
