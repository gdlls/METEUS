//! NBT (Named Binary Tag) for METEUS.
//!
//! * [`Tag`], [`Compound`], [`List`]: the value model. Compounds keep insertion order.
//! * [`read_named`] / [`write_named`]: the disk form (root type, root name, payload).
//! * [`read_unnamed`] / [`write_unnamed`]: the network form used since 1.20.2 (no root name).
//! * Strings use Java's *modified UTF-8* ([`mutf8`]).
//! * Reading is bounded by [`Limits`] (input size and nesting depth), like vanilla `NbtAccounter`.
//! * `Display` on [`Tag`] prints SNBT for debugging.

pub mod mutf8;
mod read;
mod snbt;
mod tag;
mod write;

pub use read::{Limits, NbtError, read_named, read_unnamed};
pub use tag::{Compound, List, Tag, TagType};
pub use write::{write_named, write_tag_payload, write_unnamed};
