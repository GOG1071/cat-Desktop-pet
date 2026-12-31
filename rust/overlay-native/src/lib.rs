//! Library half of `CatCursorPetNative`, split out so the protocol, compose and audio logic is testable without a
//! compositor. Linux only, like the crate (dependencies are Linux-only). Contract: plans/native-linux-renderer/contract.md.
#![cfg(target_os = "linux")]

pub mod audio;
pub mod compose;
pub mod engine;
pub mod host;
pub mod protocol;
