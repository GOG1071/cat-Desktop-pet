# Node 0-root: Story mode (root)

Identity: root of the merge-up tree for `plans/story-mode`. Root does phase 1 (contract stubs, setting, caps, cat cap
removal, fixture) BEFORE spawning children, then merges 1-model, 2-engine, 3-render and 4-panel, then does phases 6
and 7 and opens the single PR. Decisions D1-D12 and DD1-DD7 from `README.md` are closed. Subtree budget: 440 turns for
the four leaves plus the root's own phases.

```json
{
  "id": "0-root",
  "plan": "plans/story-mode/tree/0-root.md",
  "tier": "L",
  "parent": "none",
  "mergeUpTree": true,
  "goal": "Story mode game layer beside a renamed Sandbox mode, rules in rust/src, on-screen parts in the Linux native engine",
  "requirement": "Every phase Accept in plans/story-mode passes; Sandbox behaviour traces unchanged; Story disabled with a reason where the overlay lacks the story cap",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--story-mode--root" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 300 },
  "allowed_files": [
    "plans/story-mode/**",
    "rust/src/**",
    "rust/story-model/**",
    "rust/Cargo.toml",
    "rust/Cargo.lock",
    "rust/tests/**",
    "rust/cat-engine/**",
    "rust/overlay-native/**",
    "www/pet-app.js",
    "electron/panel.html",
    "tools/story/**",
    "tools/real-session/story-play-check.sh",
    ".github/workflows/linux-tests.yml",
    "README.md",
    "docs/story-mode.md"
  ],
  "context": [
    { "path": "plans/story-mode/contract.md", "lines": "1-140", "why": "protocol, types, coat spec, availability, save file" },
    { "path": "plans/story-mode/README.md", "lines": "1-300", "why": "balance numbers and decision register" },
    { "path": "rust/src/main.rs", "lines": "801-910", "why": "helper line handler and panel IPC" }
  ],
  "skills_to_read": ["t1k-cook"],
  "interface": {
    "provides": [
      { "path": "plans/story-mode/contract.md", "export": "C1-C6 rev 1" },
      { "path": "rust/story-model/src/lib.rs", "export": "Story StoryCat Needs CoatSpec Pickup StoryEvent StoryOut" },
      { "path": "rust/cat-engine/src/contract.rs", "export": "Item::Pickup PickupView PickupKind" }
    ],
    "consumes": []
  },
  "decisions_made": [
    "D1 Story offered only with the story cap from the native helper",
    "D2 rules in the rust/story-model crate, engine draws and reports",
    "D3 mulberry32 shared as source via a path include",
    "D4 story.json versioned, atomic, never overwritten on error",
    "D5 engine Story code gated by config.story, traces unchanged",
    "D6 coat spec is a base key plus 7 palette fields, resolved by lib.rs coat_key_for_spec",
    "D7 one global pity counter",
    "D8 engine pet index equals story cat index",
    "D9 panel check with node vm, no npm dependency",
    "D10 sprites and coats judged by eye in phase 7",
    "D11 needs shown in the panel only",
    "D12 root merges lanes and opens the one PR"
  ],
  "invariants": ["Sandbox settings.json and config unchanged for existing users", "behaviour_trace stays green without re-recording", "no new third-party dependency; the only new crate is the in-repo rust/story-model (D2)"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["rust/overlay-native/tests/protocol_test.rs"], "command": "bash rust/tests/accept-phase1.sh", "red_before": true },
  "done_when": ["bash rust/tests/accept-story.sh exits 0", "bash tools/real-session/story-play-check.sh exits 0"],
  "lint_command": "cargo clippy --manifest-path rust/Cargo.toml --workspace",
  "reserved_files": ["rust/overlay-gtk4/**", "android/**", "www/engine/**"],
  "forbidden": ["editing Provides after children spawn", "changing Windows or macOS Sandbox behaviour", "adding a third-party dependency"],
  "resources": { "agent": "t1k-tree-node", "mcpServers": [], "spawnShape": "native", "subtreeTurns": 600, "slot": "root", "diskMB": 6000, "gateCpu": "4 cores" }
}
```
