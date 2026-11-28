//! Pure domain logic. No I/O, no unsafe, no platform dependencies.

pub mod chord;
pub mod error;

pub use chord::{Chord, ChordId, KeyCode, Modifiers};
pub use error::{new_trace_id, ErrorClass, ErrorInfo, Result, WShortError};
