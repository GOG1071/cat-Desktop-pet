// SPIKE crate root. `contract` is the real cat-engine contract; `render` is a copy of cat-engine's render modules with the
// tiny-skia canvas replaced by a vello one (see src/render/canvas.rs).
pub use cat_engine::contract;
pub mod demo;
pub mod gpu;
pub mod render;
