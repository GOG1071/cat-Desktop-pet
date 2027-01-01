# Node 4-panel: panel UI (leaf, phase 5)

Brief: `plans/story-mode/phase-5-panel-ui.md`. Reads `__panelState.story` and `catWarnAbove` and calls
`panelAPI.storyAction` (the phase-1 shim); never edits Rust or `www/`.

```json
{
  "id": "4-panel",
  "plan": "plans/story-mode/tree/4-panel.md",
  "tier": "M",
  "parent": "0-root",
  "goal": "Sandbox and Story panel: mode switch, onboarding, needs bars, shop, wake, reset with a confirm step, hidden Sandbox controls, 20-cat warning",
  "requirement": "bun tools/story/panel-check.mjs exits 0 over the story and sandbox fixtures",
  "workspace": { "mode": "worktree", "path": "/home/gog1071/Projects/cat-Desktop-pet-worktrees/cat-Desktop-pet--story-mode--4-panel" },
  "report": { "to": "0-root", "via": "final-message" },
  "budget": { "maxTurns": 100 },
  "allowed_files": ["electron/panel.html", "tools/story/**"],
  "context": [
    { "path": "electron/panel.html", "lines": "200-520", "why": "controls and script" },
    { "path": "plans/story-mode/phase-5-panel-ui.md", "lines": "1-80", "why": "state shape and steps" },
    { "path": "rust/src/assets.rs", "lines": "50-70", "why": "panelAPI shim" }
  ],
  "skills_to_read": [],
  "interface": {
    "provides": [{ "path": "electron/panel.html", "export": "story view" }],
    "consumes": [{ "path": "rust/src/assets.rs", "export": "panelAPI.storyAction" }]
  },
  "decisions_made": ["D1 Story disabled with a reason", "D9 node vm panel check", "D11 needs in the panel only"],
  "invariants": ["the panel computes no rule", "Sandbox controls unchanged in Sandbox", "no new dependency"],
  "escalation": "BLOCKED-DECISION to parent",
  "tests": { "paths": ["tools/story/panel-check.mjs", "rust/overlay-native/tests/protocol_test.rs"], "command": "bun tools/story/panel-check.mjs", "red_before": true },
  "done_when": ["bun tools/story/panel-check.mjs exits 0"],
  "lint_command": "bun tools/story/panel-check.mjs",
  "reserved_files": ["rust/**", "www/**"],
  "forbidden": ["opening a PR", "editing Provides", "adding a dependency"],
  "resources": { "agent": "t1k-fullstack-developer", "mcpServers": [], "spawnShape": "routed", "subtreeTurns": 100, "slot": "depth-1 fan-out", "diskMB": 1000, "gateCpu": "1 core" }
}
```
