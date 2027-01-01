# Node 1-model: story model (leaf, phase 2)

Brief: `plans/story-mode/phase-2-story-model.md`. Consumes the phase-1 types in `rust/story-model/src/lib.rs` and never
edits their definitions. Never touches `main.rs`, `config.rs` or `story_wire.rs`.

```json
{
  "id": "1-model",
  "plan": "plans/story-mode/tree/1-model.md",
  "tier": "M",
  "parent": "0-root",
  "goal": "Pure seeded Story model in the rust/story-model crate: needs, pickups, shop, interactions, breeding with pity, coat blend, offline catch-up, protocol encode and decode, save file",
  "requirement": "bash rust/tests/accept-story-model.sh exits 0 and every number comes from balance.rs",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--story-mode--1-model" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 120 },
  "allowed_files": ["rust/story-model/**", "rust/tests/accept-story-model.sh"],
  "context": [
    { "path": "plans/story-mode/README.md", "lines": "70-130", "why": "balance table" },
    { "path": "plans/story-mode/contract.md", "lines": "1-140", "why": "C2 C3 C4 C6" },
    { "path": "rust/cat-engine/tests/fixtures/story-protocol.jsonl", "lines": "1-40", "why": "shared protocol fixture" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "rust/story-model/src/lib.rs", "export": "Story::step on_event buy_and_feed onboard wake resume proto save load reset" }],
    "consumes": [{ "path": "rust/story-model/src/lib.rs", "export": "Story StoryCat Needs CoatSpec Pickup StoryEvent StoryOut" }]
  },
  "decisions_made": ["D2 pure model, no clock reads", "D3 shared mulberry32 source", "D4 save file rules", "D7 global pity"],
  "invariants": ["no literal balance number outside balance.rs", "no I/O outside save.rs", "no new third-party dependency (serde, serde_json only)"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/tests/accept-story-model.sh", "rust/overlay-native/tests/protocol_test.rs"], "command": "bash rust/tests/accept-story-model.sh", "red_before": true },
  "done_when": ["bash rust/tests/accept-story-model.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p story-model",
  "reserved_files": ["rust/src/main.rs", "rust/src/config.rs", "rust/src/story_wire.rs"],
  "forbidden": ["opening a PR", "editing Provides", "adding a third-party dependency"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 120, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
