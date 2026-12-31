//! Library half of `CatCursorPetNative`, split out so the protocol, compose and audio logic is testable without a
//! compositor. Linux only, like the crate (dependencies are Linux-only). Contract: plans/native-linux-renderer/contract.md.
#![cfg(target_os = "linux")]
// Pixel loops use `chunks_exact` on purpose (stable, no const-generic reshaping); the blit and render entry points take the
// canvas geometry as plain arguments, which reads better than a one-use struct.
#![allow(clippy::chunks_exact_to_as_chunks, clippy::too_many_arguments, clippy::type_complexity)]

pub mod audio;
pub mod compose;
pub mod engine;
pub mod host;
pub mod protocol;
