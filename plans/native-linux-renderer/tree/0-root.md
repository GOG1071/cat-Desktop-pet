# Node 0-root: native Linux overlay (root)

Identity: root of the merge-up tree for `plans/native-linux-renderer`. Root does phase 1 (contract, stubs, harnesses,
baseline, Cargo profile and workspace) BEFORE spawning children, then merges 1-render, 2-behaviour, 3-host and does
phases 5, 6 and 7 and the single PR. The heavy run (full workspace build + tests) happens once, here, in root-regen.

Owns: every path the plan touches (JSON below). Children get disjoint slices: render module, behaviour module + world,
host crate sources. Lanes write milestone notes to `plans/native-linux-renderer/progress/<id>.md` (N4).

Provides: contract C1-C4 in `plans/native-linux-renderer/contract.md` (rev 2); `src/contract.rs` types and stubs.

Decisions: D1-D10 and D-U1..D-U3 from `README.md`, closed.

```json
{
  "id": "0-root",
  "plan": "plans/native-linux-renderer/tree/0-root.md",
  "tier": "L",
  "parent": "none",
  "mergeUpTree": true,
  "goal": "Linux cats drawn by a native Rust helper with no WebKit process, same look and behaviour as the JS overlay",
  "requirement": "All phase Accept commands in plans/native-linux-renderer pass; Windows and macOS behaviour unchanged",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--native-linux-renderer--root" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 500 },
  "allowed_files": [
    "plans/native-linux-renderer/**",
    "rust/Cargo.toml",
    "rust/Cargo.lock",
    "rust/cat-engine/**",
    "rust/overlay-native/**",
    "tools/golden/**",
    "tools/sway-headless/**",
    "tools/real-session/**",
    "rust/src/overlay.rs",
    "rust/src/main.rs",
    "rust/src/config.rs",
    "electron/panel.html",
    "packaging/linux/**",
    ".github/workflows/release.yml",
    ".github/workflows/linux-tests.yml",
    "README.md",
    "README.vi.md"
  ],
  "context": [
    { "path": "plans/native-linux-renderer/contract.md", "lines": "1-140", "why": "protocol, engine API, assets, tolerances, budgets" },
    { "path": "rust/src/overlay.rs", "lines": "18-31", "why": "config and action envelopes" },
    { "path": "rust/overlay-gtk4/src/overlay.rs", "lines": "1-225", "why": "helper being replaced" }
  ],
  "skills_to_read": ["t1k-cook"],
  "interface": {
    "provides": [{ "path": "plans/native-linux-renderer/contract.md", "export": "C1-C4 rev 2" }, { "path": "rust/cat-engine/src/contract.rs", "export": "Rect CAT_BOX Pose DrawOpts YarnView RippleView ToastView Item Frame HostCmd LoopState OneShot AudioFrame StepOut" }],
    "consumes": []
  },
  "decisions_made": [
    "D1 cat-engine crate with render and behaviour modules, f64 outside render",
    "D2 overlay-native binary CatCursorPetNative speaks the overlay-gtk4 protocol",
    "D3 tiny-skia CPU raster, scratch pixmap per damage rect, blit with format conversion",
    "D4 goldens and traces come from the current JS; toast golden from the real WebKit page",
    "D5 coats and sounds dumped from the JS sources",
    "D6 fallback native then WebKit helper then GTK3",
    "D7 one PR opened by root",
    "D8 dependencies declared by root only, proven by dep_smoke",
    "D9 the host composes Frame items with render::draw_item; World never draws",
    "D10 JS stays for Windows macOS VRM and fallback; www drift is a CI warning only",
    "D-U1 overlay only, panel unchanged",
    "D-U2 VRM pet kind stays on the WebKit helper",
    "D-U3 native is the Default renderer key"
  ],
  "invariants": ["Windows and macOS behaviour unchanged", "no new dependency outside root", "opt-level 3 for the new crates"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/contract_test.rs"], "command": "bash tools/golden/accept-phase1.sh", "red_before": true },
  "done_when": ["bash tools/sway-headless/accept-integration.sh exits 0", "bash tools/sway-headless/measure.sh exits 0", "bash tools/real-session/ab.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml --workspace",
  "reserved_files": ["www/**", "rust/overlay-gtk4/**", "rust/src/platform.rs"],
  "forbidden": ["editing www/ JS", "changing Windows or macOS behaviour", "editing Provides after children spawn"],
  "resources": { "agent": "t1k-tree-node", "mcpServers": [], "spawnShape": "native", "subtreeTurns": 500, "slot": "root", "diskMB": 6000, "gateCpu": "4 cores" }
}
```
