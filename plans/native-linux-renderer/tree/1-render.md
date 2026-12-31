# Node 1-render: render port (leaf, phase 2)

Brief: `plans/native-linux-renderer/phase-2-render-port.md`. Consumes the root's `src/contract.rs` types; codes against
the phase-1 goldens and extents. Never touches behaviour or host code. Milestones go to `progress/1-render.md`.

```json
{
  "id": "1-render",
  "plan": "plans/native-linux-renderer/tree/1-render.md",
  "tier": "L",
  "parent": "0-root",
  "goal": "Port the drawing of www/engine/rig.js, the yarn ball, ripples and the toast to Rust on tiny-skia",
  "requirement": "Every golden matches within contract C4.1-C4.2, extents stay inside CAT_BOX, and draw p95 per cat meets C4.6",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--native-linux-renderer--1-render" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 140 },
  "allowed_files": ["rust/cat-engine/src/render/**", "rust/cat-engine/tests/render_golden.rs", "rust/cat-engine/tests/render_extents.rs", "rust/cat-engine/benches/render_bench.rs", "rust/cat-engine/tests/accept-render.sh", "plans/native-linux-renderer/progress/1-render.md"],
  "context": [
    { "path": "www/engine/rig.js", "lines": "300-1733", "why": "source of the cat port" },
    { "path": "www/pet-app.js", "lines": "307-376", "why": "yarn.draw" },
    { "path": "www/pet-app.js", "lines": "1036-1048", "why": "drawRipple" },
    { "path": "plans/native-linux-renderer/contract.md", "lines": "1-140", "why": "API, tolerances, budgets" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "rust/cat-engine/src/render/mod.rs", "export": "draw_item draw_toast" }],
    "consumes": [{ "path": "rust/cat-engine/src/contract.rs", "export": "Item Pose DrawOpts YarnView RippleView ToastView CAT_BOX" }]
  },
  "decisions_made": ["D3 tiny-skia CPU raster", "D4 goldens from the current JS", "D5 coats from assets/coats.json", "D8 no new dependency"],
  "invariants": ["draw only through draw_item and draw_toast", "no retyped coat data", "a budget miss is reported, never loosened"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/contract_test.rs", "rust/cat-engine/tests/golden/"], "command": "bash rust/cat-engine/tests/accept-render.sh", "red_before": true },
  "done_when": ["bash rust/cat-engine/tests/accept-render.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p cat-engine",
  "reserved_files": ["rust/cat-engine/src/contract.rs", "rust/cat-engine/src/lib.rs", "rust/cat-engine/src/behaviour/**", "rust/cat-engine/src/world.rs"],
  "forbidden": ["opening a PR", "editing Provides", "adding a dependency"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 140, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
