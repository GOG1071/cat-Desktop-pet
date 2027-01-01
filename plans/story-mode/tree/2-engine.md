# Node 2-engine: engine behaviour (leaf, phase 3)

Brief: `plans/story-mode/phase-3-engine-behaviour.md`. Codes against `contract.rs` and the `story::frame_items` hook
phase 1 put in `world.rs`; never touches `render/`, `world.rs`, `lib.rs` or `contract.rs`.

```json
{
  "id": "2-engine",
  "plan": "plans/story-mode/tree/2-engine.md",
  "tier": "M",
  "parent": "0-root",
  "goal": "Pickups, user and cat catching, spec coats, per-cat speed and act events in the cat-engine World, all gated by config.story",
  "requirement": "story_engine tests pass and behaviour_trace stays green unchanged",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--story-mode--2-engine" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 120 },
  "allowed_files": ["rust/cat-engine/src/behaviour/**", "rust/cat-engine/tests/story_engine*"],
  "context": [
    { "path": "rust/cat-engine/src/behaviour/host.rs", "lines": "50-550", "why": "yarn hitbox message, config sync and fast_down" },
    { "path": "rust/cat-engine/src/behaviour/social.rs", "lines": "160-200", "why": "add_act hook" },
    { "path": "plans/story-mode/contract.md", "lines": "1-140", "why": "C2 messages" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "rust/cat-engine/src/behaviour/story.rs", "export": "frame_items pickups events" }],
    "consumes": [
      { "path": "rust/cat-engine/src/contract.rs", "export": "Item PickupView PickupKind" },
      { "path": "rust/cat-engine/src/lib.rs", "export": "coat_key_for_spec" }
    ]
  },
  "decisions_made": ["D5 gated by config.story", "D6 coat spec via coat_key_for_spec", "D8 index identity"],
  "invariants": ["no RNG draw while story is off", "no rule decided in the engine", "no new third-party dependency"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/story_engine.rs", "rust/overlay-native/tests/protocol_test.rs"], "command": "bash rust/cat-engine/tests/story_engine_accept.sh", "red_before": true },
  "done_when": ["bash rust/cat-engine/tests/story_engine_accept.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p cat-engine",
  "reserved_files": ["rust/cat-engine/src/render/**", "rust/cat-engine/src/world.rs", "rust/cat-engine/src/lib.rs", "rust/cat-engine/src/contract.rs"],
  "forbidden": ["opening a PR", "editing Provides", "adding a third-party dependency", "re-recording behaviour traces"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 120, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
