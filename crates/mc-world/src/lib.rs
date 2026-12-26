//! World storage for METEUS.
//!
//! * readers for slime v13 maps, Anvil region worlds and Sponge schematics into the
//!   format-neutral [`raw::RawChunk`] model (block state names);
//! * [`chunk`]: id-based chunks, shared [`chunk::Template`]s and copy-on-write
//!   [`chunk::World`]s;
//! * [`encode`]: sections, heightmaps and light in the wire format of each protocol.

pub mod anvil;
pub mod chunk;
pub mod encode;
pub mod light;
pub mod palette;
pub mod raw;
pub mod schem;
pub mod slime;

pub use raw::{BlockStateName, RawChunk, RawSection, WorldError};
