//! Everything galata-controlroom does that needs no window: reaching
//! galata-markets, reading what it serves of the algos, and deciding how each
//! one stands.
//!
//! This crate links no UI toolkit, so all of it is tested with `cargo test`.

pub mod address;
pub mod feed;
pub mod format;
pub mod markets;
pub mod secrets;
pub mod state;
pub mod store;
pub mod tuning;
