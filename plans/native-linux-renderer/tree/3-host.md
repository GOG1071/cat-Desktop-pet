# Node 3-host: native Wayland host (leaf, phase 4)

Brief: `plans/native-linux-renderer/phase-4-wayland-host.md`. Links the phase-1 stubs (`World`, `render::draw_item`)
until the engine leaves merge. Never touches cat-engine. Milestones go to `progress/3-host.md`.

```json
{
  "id": "3-host",
  "plan": "plans/native-linux-renderer/tree/3-host.md",
  "tier": "L",
  "parent": "0-root",
  "goal": "CatCursorPetNative binary: SCTK layer surface, shm pool with damage and format conversion, input region, outputs, watchdog, contract C1 protocol, audio",
  "requirement": "Protocol, compose and audio tests pass and the headless Sway smoke shows map after r, ready, click-through, yarn region, exit 11 and clean quit",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--native-linux-renderer--3-host" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 100 },
  "allowed_files": ["rust/overlay-native/src/**", "rust/overlay-native/tests/protocol_test.rs", "rust/overlay-native/tests/compose_test.rs", "rust/overlay-native/tests/audio_test.rs", "rust/overlay-native/tests/fixtures/**", "rust/overlay-native/tests/accept-host.sh", "plans/native-linux-renderer/progress/3-host.md"],
  "context": [
    { "path": "rust/overlay-gtk4/src/overlay.rs", "lines": "1-225", "why": "behaviour to match, watch_frames" },
    { "path": "plans/native-linux-renderer/contract.md", "lines": "1-140", "why": "protocol C1, AudioFrame, exit codes" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "rust/overlay-native/src/main.rs", "export": "CatCursorPetNative binary, exit codes 0 10 11 12" }],
    "consumes": [{ "path": "rust/cat-engine/src/world.rs", "export": "World new apply step" }, { "path": "rust/cat-engine/src/render/mod.rs", "export": "draw_item draw_toast" }]
  },
  "decisions_made": ["D2 same protocol as overlay-gtk4", "D3 scratch pixmap per damage rect and format-converting blit", "D8 no new dependency", "D9 the host composes Frame"],
  "invariants": ["no GTK or WebKit linkage", "empty input region at map", "never draw tiny-skia straight into shm bytes"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/contract_test.rs", "tools/sway-headless/run.sh"], "command": "bash rust/overlay-native/tests/accept-host.sh", "red_before": true },
  "done_when": ["bash rust/overlay-native/tests/accept-host.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p overlay-native",
  "reserved_files": ["rust/overlay-native/Cargo.toml", "rust/cat-engine/**"],
  "forbidden": ["opening a PR", "editing Provides", "adding a dependency"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 100, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
