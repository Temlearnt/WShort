//! Pure domain logic. No I/O, no unsafe, no platform dependencies.

pub mod chord;

pub use chord::{Chord, ChordId, KeyCode, Modifiers};
