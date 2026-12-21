//! The keyboard: key state (`keyboard_scan`) and events (`event_get`).
//!
//! Key numbers are those of the public EADK API (`eadk_key_*`). An event is a
//! number: the key's, plus 54 when `shift` is active, 108 with `alpha`, and
//! 162 with both (the keyboard has 9 rows of 6 keys). Long-press repeat follows that
//! of the Epsilon kernel (see `Keyboard::repeat_delay_ms`).

use std::collections::VecDeque;

/// The calculator keys (value = bit number in the keyboard state).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Key {
    Left = 0,
    Up = 1,
    Down = 2,
    Right = 3,
    Ok = 4,
    Back = 5,
    Home = 6,
    OnOff = 8,
    Shift = 12,
    Alpha = 13,
    Xnt = 14,
    Var = 15,
    Toolbox = 16,
    Backspace = 17,
    Exp = 18,
    Ln = 19,
    Log = 20,
    Imaginary = 21,
    Comma = 22,
    Power = 23,
    Sine = 24,
    Cosine = 25,
    Tangent = 26,
    Pi = 27,
    Sqrt = 28,
    Square = 29,
    Seven = 30,
    Eight = 31,
    Nine = 32,
    LeftParenthesis = 33,
    RightParenthesis = 34,
    Four = 36,
    Five = 37,
    Six = 38,
    Multiplication = 39,
    Division = 40,
    One = 42,
    Two = 43,
    Three = 44,
    Plus = 45,
    Minus = 46,
    Zero = 48,
    Dot = 49,
    Ee = 50,
    Ans = 51,
    Exe = 52,
}

impl Key {
    pub const ALL: [Key; 46] = [
        Key::Left,
        Key::Up,
        Key::Down,
        Key::Right,
        Key::Ok,
        Key::Back,
        Key::Home,
        Key::OnOff,
        Key::Shift,
        Key::Alpha,
        Key::Xnt,
        Key::Var,
        Key::Toolbox,
        Key::Backspace,
        Key::Exp,
        Key::Ln,
        Key::Log,
        Key::Imaginary,
        Key::Comma,
        Key::Power,
        Key::Sine,
        Key::Cosine,
        Key::Tangent,
        Key::Pi,
        Key::Sqrt,
        Key::Square,
        Key::Seven,
        Key::Eight,
        Key::Nine,
        Key::LeftParenthesis,
        Key::RightParenthesis,
        Key::Four,
        Key::Five,
        Key::Six,
        Key::Multiplication,
        Key::Division,
        Key::One,
        Key::Two,
        Key::Three,
        Key::Plus,
        Key::Minus,
        Key::Zero,
        Key::Dot,
        Key::Ee,
        Key::Ans,
        Key::Exe,
    ];

    /// Name of the key in the EADK API, without the `eadk_key_` prefix (`ok`, `left_parenthesis`...).
    pub fn name(self) -> &'static str {
        KEY_NAMES
            .iter()
            .find(|(_, k)| *k == self)
            .map_or("?", |(n, _)| n)
    }

    /// The key with this name.
    pub fn from_name(name: &str) -> Option<Key> {
        KEY_NAMES.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
    }

    /// Bit number of the key.
    pub fn bit(self) -> u32 {
        u32::from(self as u8)
    }

    /// The key with this number, if there is one.
    pub fn from_bit(bit: u32) -> Option<Key> {
        Self::ALL.into_iter().find(|k| k.bit() == bit)
    }
}

const KEY_NAMES: [(&str, Key); 46] = [
    ("left", Key::Left),
    ("up", Key::Up),
    ("down", Key::Down),
    ("right", Key::Right),
    ("ok", Key::Ok),
    ("back", Key::Back),
    ("home", Key::Home),
    ("on_off", Key::OnOff),
    ("shift", Key::Shift),
    ("alpha", Key::Alpha),
    ("xnt", Key::Xnt),
    ("var", Key::Var),
    ("toolbox", Key::Toolbox),
    ("backspace", Key::Backspace),
    ("exp", Key::Exp),
    ("ln", Key::Ln),
    ("log", Key::Log),
    ("imaginary", Key::Imaginary),
    ("comma", Key::Comma),
    ("power", Key::Power),
    ("sine", Key::Sine),
    ("cosine", Key::Cosine),
    ("tangent", Key::Tangent),
    ("pi", Key::Pi),
    ("sqrt", Key::Sqrt),
    ("square", Key::Square),
    ("seven", Key::Seven),
    ("eight", Key::Eight),
    ("nine", Key::Nine),
    ("left_parenthesis", Key::LeftParenthesis),
    ("right_parenthesis", Key::RightParenthesis),
    ("four", Key::Four),
    ("five", Key::Five),
    ("six", Key::Six),
    ("multiplication", Key::Multiplication),
    ("division", Key::Division),
    ("one", Key::One),
    ("two", Key::Two),
    ("three", Key::Three),
    ("plus", Key::Plus),
    ("minus", Key::Minus),
    ("zero", Key::Zero),
    ("dot", Key::Dot),
    ("ee", Key::Ee),
    ("ans", Key::Ans),
    ("exe", Key::Exe),
];

/// Number of events per "plane" (normal, shift, alpha, shift+alpha): 9 rows × 6 columns.
pub const EVENTS_PER_PLANE: u16 = 54;
/// Number of the "nothing" event (delay elapsed): the first special event.
pub const EVENT_NONE: u16 = 4 * EVENTS_PER_PLANE;

/// The events that repeat as long as the key stays pressed: arrows, backspace and clear,
/// and the arrows with shift (read from the Epsilon 26.4.0 kernel).
pub fn is_repeatable(event: u16) -> bool {
    const SHIFT_ARROWS: std::ops::Range<u16> = EVENTS_PER_PLANE..EVENTS_PER_PLANE + 4;
    matches!(event, 0..=3 | 5 | 17) || SHIFT_ARROWS.contains(&event)
}

/// The pressed key whose event repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Repeat {
    pub(super) key: Key,
    pub(super) event: u16,
}

/// What the `Home` key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeBehavior {
    /// As on the device: the kernel takes control back and quits the app.
    ExitApp,
    /// The app receives the key like the others (as with the DFU workaround).
    Deliver,
}

/// Keyboard state.
#[derive(Debug, Clone)]
pub struct Keyboard {
    state: u64,
    events: VecDeque<u16>,
    shift: bool,
    alpha: bool,
    alpha_lock: bool,
    pub home: HomeBehavior,
    exit_requested: bool,
    repeat: Option<Repeat>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            state: 0,
            events: VecDeque::new(),
            shift: false,
            alpha: false,
            alpha_lock: false,
            home: HomeBehavior::ExitApp,
            exit_requested: false,
            repeat: None,
        }
    }
}

/// At most as many pending events (the real keyboard only keeps a limited number).
const MAX_PENDING_EVENTS: usize = 64;

impl Keyboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keys currently pressed (bit `Key::bit`), value of `keyboard_scan`.
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Replaces the key state without producing events.
    pub fn set_state(&mut self, state: u64) {
        self.state = state;
    }

    /// True if the user asked to quit the app (`Home` key).
    pub fn exit_requested(&self) -> bool {
        self.exit_requested
    }

    pub fn clear_exit_request(&mut self) {
        self.exit_requested = false;
    }

    /// Tells whether `shift`, `alpha`, locked `alpha` are active.
    pub fn modifiers(&self) -> (bool, bool, bool) {
        (self.shift, self.alpha, self.alpha_lock)
    }

    /// Forces the state of `shift` and `alpha` (locked or not), as an app does that
    /// manages its own keyboard. A lock implies `alpha`.
    pub fn set_modifiers(&mut self, shift: bool, alpha: bool, alpha_lock: bool) {
        self.shift = shift;
        self.alpha = alpha || alpha_lock;
        self.alpha_lock = alpha_lock;
    }

    /// Presses a key: updates the state and produces its event.
    pub fn press(&mut self, key: Key) {
        let already = self.state >> key.bit() & 1 != 0;
        self.state |= 1 << key.bit();
        if already {
            return;
        }
        match key {
            Key::Home if self.home == HomeBehavior::ExitApp => {
                self.exit_requested = true;
                return;
            }
            Key::Shift => self.shift = !self.shift,
            Key::Alpha => {
                if self.shift {
                    self.alpha_lock = true;
                    self.alpha = true;
                    self.shift = false;
                } else {
                    self.alpha = !self.alpha;
                    self.alpha_lock = false;
                }
            }
            _ => {}
        }
        let modifier = u16::from(self.shift) + 2 * u16::from(self.alpha);
        let event = match key {
            Key::Shift | Key::Alpha => key.bit() as u16,
            _ => key.bit() as u16 + modifier * EVENTS_PER_PLANE,
        };
        if !matches!(key, Key::Shift | Key::Alpha) {
            self.shift = false;
            if !self.alpha_lock {
                self.alpha = false;
            }
        }
        self.push_event(event);
        // A new key stops the repeat of the previous one.
        self.repeat = is_repeatable(event).then_some(Repeat { key, event });
    }

    /// Releases a key.
    pub fn release(&mut self, key: Key) {
        self.state &= !(1 << key.bit());
        if self.repeat.is_some_and(|r| r.key == key) {
            self.repeat = None;
        }
    }

    /// The event that repeats, as long as its key stays pressed.
    pub fn repeating(&self) -> Option<u16> {
        self.repeat.map(|r| r.event)
    }

    /// Adds an event to the queue (for a host that wants to build them directly).
    pub fn push_event(&mut self, event: u16) {
        if self.events.len() < MAX_PENDING_EVENTS {
            self.events.push_back(event);
        }
    }

    /// Takes the oldest pending event.
    pub fn pop_event(&mut self) -> Option<u16> {
        self.events.pop_front()
    }

    pub fn pending_events(&self) -> usize {
        self.events.len()
    }
}

// ---- saving the state (`.nds` format) ---------------------------------------------------------

use crate::json::{Value, ValueExt};

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value, String> {
    value
        .get(name)
        .ok_or_else(|| format!("missing field `{name}`"))
}

fn flag(value: &Value, name: &str) -> Result<bool, String> {
    field(value, name)?
        .as_bool()
        .ok_or_else(|| format!("`{name}`: true or false is expected"))
}

impl Keyboard {
    pub fn to_state(&self) -> Value {
        let repeat = self.repeat.as_ref().map(|r| {
            Value::object()
                .with("key", r.key.name())
                .with("event", r.event)
        });
        Value::object()
            .with("state", self.state.to_string())
            .with(
                "events",
                self.events
                    .iter()
                    .map(|&e| Value::from(e))
                    .collect::<Vec<_>>(),
            )
            .with("shift", self.shift)
            .with("alpha", self.alpha)
            .with("alpha_lock", self.alpha_lock)
            .with("home_delivers", self.home == HomeBehavior::Deliver)
            .with("exit_requested", self.exit_requested)
            .with("repeat", repeat.unwrap_or(Value::Null))
    }

    pub fn restore_state(&mut self, v: &Value) -> Result<(), String> {
        let state = field(v, "state")?
            .as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or("`state`: a 64-bit integer written as text is expected")?;
        let events = field(v, "events")?
            .as_array()
            .ok_or("`events`: a list is expected")?
            .iter()
            .map(|e| {
                e.as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or("`events`: invalid event number")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let repeat = match field(v, "repeat")? {
            Value::Null => None,
            r => Some(Repeat {
                key: field(r, "key")?
                    .as_str()
                    .and_then(Key::from_name)
                    .ok_or("`repeat.key`: unknown key")?,
                event: field(r, "event")?
                    .as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or("`repeat.event` is invalid")?,
            }),
        };
        self.state = state;
        self.events = events.into();
        self.shift = flag(v, "shift")?;
        self.alpha = flag(v, "alpha")?;
        self.alpha_lock = flag(v, "alpha_lock")?;
        self.home = if flag(v, "home_delivers")? {
            HomeBehavior::Deliver
        } else {
            HomeBehavior::ExitApp
        };
        self.exit_requested = flag(v, "exit_requested")?;
        self.repeat = repeat;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_numbers_match_the_public_api() {
        assert_eq!(Key::Left.bit(), 0);
        assert_eq!(Key::Ok.bit(), 4);
        assert_eq!(Key::Shift.bit(), 12);
        assert_eq!(Key::Exe.bit(), 52);
        assert_eq!(Key::ALL.len(), 46);
        for key in Key::ALL {
            assert_eq!(Key::from_bit(key.bit()), Some(key));
        }
        assert_eq!(Key::from_bit(7), None);
        assert_eq!(Key::from_bit(35), None);
    }

    #[test]
    fn keys_have_unique_api_names() {
        for key in Key::ALL {
            assert_eq!(Key::from_name(key.name()), Some(key));
        }
        assert_eq!(Key::from_name("nope"), None);
        assert_eq!(Key::LeftParenthesis.name(), "left_parenthesis");
    }

    #[test]
    fn pressing_sets_the_state_and_queues_an_event() {
        let mut k = Keyboard::new();
        k.press(Key::Ok);
        assert_eq!(k.state(), 1 << 4);
        assert_eq!(k.pop_event(), Some(4));
        assert_eq!(k.pop_event(), None);
        k.release(Key::Ok);
        assert_eq!(k.state(), 0);
    }

    #[test]
    fn holding_a_key_does_not_repeat_its_event() {
        let mut k = Keyboard::new();
        k.press(Key::Left);
        k.press(Key::Left);
        assert_eq!(k.pending_events(), 1);
    }

    #[test]
    fn shift_applies_to_the_next_key_only() {
        let mut k = Keyboard::new();
        k.press(Key::Shift);
        k.press(Key::One);
        k.press(Key::Two);
        assert_eq!(k.pop_event(), Some(12));
        assert_eq!(k.pop_event(), Some(42 + 54));
        assert_eq!(k.pop_event(), Some(43));
    }

    #[test]
    fn shift_then_alpha_locks_alpha() {
        let mut k = Keyboard::new();
        k.press(Key::Shift);
        k.press(Key::Alpha);
        assert_eq!(k.modifiers(), (false, true, true));
        k.press(Key::Sine);
        k.press(Key::Cosine);
        let events: Vec<_> = std::iter::from_fn(|| k.pop_event()).collect();
        assert_eq!(events, [12, 13, 24 + 108, 25 + 108]);
        k.release(Key::Alpha);
        k.press(Key::Alpha);
        assert!(!k.modifiers().1);
    }

    #[test]
    fn home_requests_exit_or_is_delivered() {
        let mut k = Keyboard::new();
        k.press(Key::Home);
        assert!(k.exit_requested());
        assert_eq!(k.pending_events(), 0);

        let mut k = Keyboard::new();
        k.home = HomeBehavior::Deliver;
        k.press(Key::Home);
        assert!(!k.exit_requested());
        assert_eq!(k.pop_event(), Some(6));
    }

    #[test]
    fn the_event_queue_is_bounded() {
        let mut k = Keyboard::new();
        for _ in 0..1000 {
            k.push_event(1);
        }
        assert_eq!(k.pending_events(), MAX_PENDING_EVENTS);
    }
}
