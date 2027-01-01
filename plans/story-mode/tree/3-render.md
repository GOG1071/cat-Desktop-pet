# Node 3-render: renderer (leaf, phase 4)

Brief: `plans/story-mode/phase-4-engine-render.md`. Fills the empty `Item::Pickup` arms and the `register_spec` stub
phase 1 left; never touches `behaviour/`, `world.rs`, `lib.rs` or `contract.rs`.

```json
{
  "id": "3-render",
  "plan": "plans/story-mode/tree/3-render.md",
  "tier": "M",
  "parent": "0-root",
  "goal": "Draw the coin and gem pickups with the existing canvas primitives and register spec coats for the cat drawing",
  "requirement": "story_render tests pass and render_golden and render_extents stay green",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--story-mode--3-render" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 100 },
  "allowed_files": ["rust/cat-engine/src/render/**", "rust/cat-engine/tests/story_render*"],
  "context": [
    { "path": "rust/cat-engine/src/render/coat.rs", "lines": "60-190", "why": "Coat and the coat table" },
    { "path": "rust/cat-engine/src/render/canvas.rs", "lines": "1-200", "why": "drawing primitives" },
    { "path": "plans/story-mode/contract.md", "lines": "90-130", "why": "C4 coat spec" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [
      { "path": "rust/cat-engine/src/render/coat.rs", "export": "register_spec" },
      { "path": "rust/cat-engine/src/render/pickup.rs", "export": "draw_pickup" }
    ],
    "consumes": [{ "path": "rust/cat-engine/src/contract.rs", "export": "Item PickupView PickupKind" }]
  },
  "decisions_made": ["D6 coat spec merge and registry", "D10 no pinned goldens for the new sprites"],
  "invariants": ["cat drawing unchanged for built-in coats", "no new asset file", "no new dependency"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/story_render.rs", "rust/overlay-native/tests/protocol_test.rs"], "command": "bash rust/cat-engine/tests/story_render_accept.sh", "red_before": true },
  "done_when": ["bash rust/cat-engine/tests/story_render_accept.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p cat-engine",
  "reserved_files": ["rust/cat-engine/src/behaviour/**", "rust/cat-engine/src/world.rs", "rust/cat-engine/src/lib.rs", "rust/cat-engine/src/contract.rs"],
  "forbidden": ["opening a PR", "editing Provides", "adding a dependency", "re-pinning existing goldens"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 100, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
