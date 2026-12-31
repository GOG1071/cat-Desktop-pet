# Phase 5: Integration, picker, fallback, packaging, CI, docs (serial)

Lane: serial
Depends-on: 2, 3, 4
AI wall-clock: 4 h
Owns: `rust/src/overlay.rs`, `rust/src/main.rs`, `rust/src/config.rs`, `electron/panel.html`, `packaging/linux/install-files.sh`, `packaging/linux/build-deb.sh`, `packaging/linux/PKGBUILD`, `.github/workflows/release.yml`, `README.md`, `README.vi.md`
Creates: `.github/workflows/linux-tests.yml`, `rust/overlay-native/tests/blit_world_test.rs`, `tools/sway-headless/accept-integration.sh`
Accept: `bash tools/sway-headless/accept-integration.sh`
Tree node: `tree/0-root.md` (root, after merging the three leaves)

## Goal

Merge the three lanes, wire the native helper in as the Linux default with a fallback chain, and wire CI.

What reaches other OSes: `rust/src/overlay.rs`'s `helper` module and `RENDERERS` (`rust/src/config.rs:40-49`) compile
on every target; the changes there are additive (a binary parameter, one label). `electron/panel.html` is shared and
already titled "Renderer (Linux)" (:283); only the first pill's label and title change, still 5 pills (`grid-5`, :284).
Behaviour changes run only on Linux layer-shell (`build_linux_overlay`, `rust/src/main.rs:277-303`).

- Picker: key `""` means native; label "Native" in `RENDERERS` (also used by the post-switch toast,
  `rust/src/main.rs:789`) and in the panel; `gl`, `vulkan`, `cairo` keep the WebKit helper; `gtk3` unchanged; no new key.
- `Helper::spawn` (`rust/src/overlay.rs:196-204`, binary hardcoded at :197) takes the binary name.
- Gate unchanged (`rust/src/main.rs:287`): X11 and GNOME keep the GTK3/wry overlay; KDE Wayland and wlroots get native;
  `rust/src/kwin_cursor.rs` is unaffected.
- `petKind: "vrm"` (D-U2): WebKit helper; a runtime petKind change across that line restarts the overlay
  (`restart_overlay!`, `rust/src/main.rs:515-531`).
- Fallback (D6): native spawn error, exit before `ready`, or crash after `ready` -> log the exit code and reason,
  restart once with the WebKit helper for this session, then GTK3; the quit at `rust/src/main.rs:811-815` stays only
  for the last fallback.
- Packaging: ship `CatCursorPetNative` (`packaging/linux/*`); `release.yml` `ldd` checks (:80, :103) cover it and assert
  no `libwebkit*`/`libgtk*`.
- CI (B5): `linux-tests.yml` on `pull_request` and `push` (release.yml runs only on `workflow_dispatch` and tags,
  `.github/workflows/release.yml:7-10`): installs Rust, Bun and the JS harness deps, runs the contract, render and
  behaviour tests and the host unit tests (no compositor needed); the www/ drift check (C3) only warns.
- Docs: `README.md:194-202` and `README.vi.md`; note that the README CPU table is the WebKit build until phase 7 runs.

Tests: `blit_world_test.rs` (B6) builds a real `World` with the orange coat, composes one frame through the real
`render::draw_item` and the ARGB8888 blit, and asserts a fur pixel's bytes are the golden's RGBA in B,G,R,A order.
`accept-integration.sh`: workspace build; `ldd` of `CatCursorPetNative` has no webkit or gtk; `blit_world_test`;
headless Sway: `CatCursorPet` with renderer `""` has no `WebKitWebProcess` under the overlay helper after `ready` (the
panel webview is built at startup, `rust/src/main.rs:441-460`, so the check scopes to the helper tree and says so); kill
the native helper and assert the WebKit helper took over with the reason logged.
