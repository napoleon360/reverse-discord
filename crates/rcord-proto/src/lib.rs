//! Shared protocol: identifiers, REST bodies, gateway frames, voice signaling.
//!
//! This crate must not depend on any other workspace crate.

pub mod error;
pub mod gateway;
pub mod ids;
pub mod permissions;
pub mod rest;
pub mod voice;

pub use error::ProtoError;
pub use ids::Snowflake;
pub use permissions::Permissions;
