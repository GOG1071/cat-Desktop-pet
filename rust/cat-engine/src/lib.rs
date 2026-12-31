//! Cat Cursor Pet engine: behaviour (controller, clips, social, yarn, roaming), the `World` that steps it, and the 2D
//! drawing of the cat, yarn, ripples and toast. No Wayland, GTK or web view: the native overlay host composes what
//! `World::step` returns with `render::draw_item`. Contract: `plans/native-linux-renderer/contract.md`.
//!
//! Phase 1 owns this file (module lines only), `contract.rs`, and the stub signatures in `render`, `behaviour`, `world`.

pub mod behaviour;
pub mod contract;
pub mod render;
pub mod world;

pub use contract::*;
pub use world::World;
