//! Shared wire types for the Discord clone: the `Serialize`/`Deserialize`
//! shapes the server and the wasm client exchange over the wire, kept here so
//! the client never has to reach into `discord-server`'s internals for a type.
//! `discord-server` re-exports this crate (`pub use cassette_wire::…`) so the
//! existing `discord_server::<module>::…` paths keep resolving.

pub mod link_previews;