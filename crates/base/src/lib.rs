//! What every stage of the compiler shares: places in the source, messages, sets and graphs.

#![forbid(unsafe_code)]

pub mod diff;
mod encoding;
mod graph;
mod hash;
mod json;
mod kept;
mod names;
mod quick;
mod report;
mod set;
mod source;
mod toml;

pub use encoding::encoding;
pub use graph::Graph;
pub use hash::Hasher;
pub use json::Json;
pub use kept::{Early, Kept, Part};
pub use names::{closest, is_of_other_system, is_standard};
pub use quick::{QuickMap, QuickSet};
pub use report::{Diagnostic, Help, Label, listed};
pub use set::Set;
pub use source::{Evaluated, Example, File, Packed, PackedProblem, Piece, Source, Span, Text, Timed};
pub use toml::Toml;

pub mod render;
