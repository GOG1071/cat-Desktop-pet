# Progress: 3-host (phase 4)

- Deviation from the frozen file list (approved by the coordinator): `rust/overlay-native/Cargo.toml` gains
  `tiny-skia = "0.12"` (same crate/version as cat-engine). The host cannot name `tiny_skia::PixmapMut`, which
  `render::draw_item` takes, without it. No other Cargo.toml or contract edit.
