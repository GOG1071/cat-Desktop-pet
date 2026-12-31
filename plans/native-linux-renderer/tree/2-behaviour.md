# Node 2-behaviour: behaviour port (leaf, phase 3)

Brief: `plans/native-linux-renderer/phase-3-behaviour-port.md`. Consumes the root's `src/contract.rs` types; codes
against the phase-1 traces. Never draws, never touches render or host code. Milestones go to `progress/2-behaviour.md`.

```json
{
  "id": "2-behaviour",
  "plan": "plans/native-linux-renderer/tree/2-behaviour.md",
  "tier": "L",
  "parent": "0-root",
  "goal": "Port clips, controller, social, yarn, roaming, resize and spawn, sound semantics and the pet-app orchestration to Rust in f64",
  "requirement": "Seeded traces, audio frames and clip samples match the phase-1 JS references within contract C4.3-C4.4, and step p95 per cat meets C4.6",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--native-linux-renderer--2-behaviour" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 140 },
  "allowed_files": ["rust/cat-engine/src/behaviour/**", "rust/cat-engine/src/world.rs", "rust/cat-engine/tests/behaviour_trace.rs", "rust/cat-engine/benches/step_bench.rs", "rust/cat-engine/tests/accept-behaviour.sh", "plans/native-linux-renderer/progress/2-behaviour.md"],
  "context": [
    { "path": "www/engine/controller.js", "lines": "1-937", "why": "state machine" },
    { "path": "www/engine/clips.js", "lines": "1-643", "why": "clips" },
    { "path": "www/pet-social.js", "lines": "1-317", "why": "social" },
    { "path": "www/pet-app.js", "lines": "99-1645", "why": "orchestration, yarn physics, roam, resize, spawn, sound" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "rust/cat-engine/src/world.rs", "export": "World new apply step" }],
    "consumes": [{ "path": "rust/cat-engine/src/contract.rs", "export": "HostCmd StepOut Frame Item AudioFrame CAT_BOX" }]
  },
  "decisions_made": ["D1 f64 in behaviour and world", "D4 traces from the current JS", "D8 no new dependency", "D9 World never draws"],
  "invariants": ["one seeded PRNG in JS call order", "sound playback stays in the host", "a budget miss is reported, never loosened"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/cat-engine/tests/contract_test.rs", "rust/cat-engine/tests/traces/"], "command": "bash rust/cat-engine/tests/accept-behaviour.sh", "red_before": true },
  "done_when": ["bash rust/cat-engine/tests/accept-behaviour.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml -p cat-engine",
  "reserved_files": ["rust/cat-engine/src/contract.rs", "rust/cat-engine/src/lib.rs", "rust/cat-engine/src/render/**"],
  "forbidden": ["opening a PR", "editing Provides", "adding a dependency"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 140, "slot": "depth-1 fan-out", "diskMB": 2000, "gateCpu": "1 core" }
}
```
