# Phase 5: Panel UI for Sandbox / Story (lane panel)

Lane: panel
Depends-on: 1
AI wall-clock: 3 h
Owns: `electron/panel.html`
Creates: `tools/story/panel-check.mjs`, `tools/story/panel-state-story.json`, `tools/story/panel-state-sandbox.json`
Accept: `bun tools/story/panel-check.mjs`
AX: n/a because the script is a local test check only

## Goal

One panel page, two modes. It reads `window.__panelState.story` and `catWarnAbove` (shape below, pushed by phase 6)
and sends Story operations with `panelAPI.storyAction(op, args)` (phase-1 shim). It never computes a rule: prices,
costs and whether an action is allowed come from the state main pushes; a refused action comes back as
`story.notice`.

State the panel reads (phase 6 adds it inside `push_panel_state`, `rust/src/main.rs:203-215`):

```
catWarnAbove: n,                                   // config.rs CAT_WARN_ABOVE (20), both modes
story: {
  available: bool, reason: string|null,            // C5: false off the native renderer, with the text to show
  error: string|null,                              // corrupt or newer save (C6): message with the file path
  onboarded: bool,
  cash: n, gems: n,
  prices: { food: n, water: n, treat: n },         // cash, cash, gems
  cats: [{ label, sex: "male"|"female", type, colour, kitten: bool, grownPct: n,
           needs: { food, water, sleep, happiness }, asleep: bool /* effective sleep: asleep or manual Sleep */,
           mode: "follow"|"roam"|"sleep" }],          // the user's mode (cat 0: StoryCat.user_mode)
  types: [{ id, label }], colours: [{ id, label, swatch }],   // from story-parts.json, for onboarding
  notice: string|null
}
```

## Steps and checks

1. Mode switch at the top: two pills "Sandbox" / "Story" (`gameMode` through the existing `updateConfig`). The Story
   pill is disabled with `story.reason` under it when `available` is false.
   Check: `bun tools/story/panel-check.mjs` (story fixture with `available: false`: Story pill disabled, reason
   shown).
2. Sandbox: exactly today's controls. When the cat count (main cat + extras) is above `catWarnAbove`, one line under
   the cat picker: "N cats: above 20 the overlay uses noticeably more CPU." (both modes).
   Check: `bun tools/story/panel-check.mjs` (21 cats show the warning; 20 do not).
3. Story onboarding (when `onboarded` is false): two cat cards, each with a Type select, a Colour select (swatch +
   label) and a Male / Female toggle that stays complementary (picking Male on one sets Female on the other). Confirm
   shows an inline second step "These can't be changed later unless you reset story data. Start?" with Start /
   Back. Start sends `storyAction('onboard', {cats:[{type, colour, sex}, {..}]})`.
   Check: `bun tools/story/panel-check.mjs` (Start sends exactly one `onboard` with one male and one female).
4. Story play view: cash and gem counters; the existing cat picker lists story cats (`label`, a male/female sign,
   "kitten" + `grownPct`); four need bars for the picked cat (food, water, sleep, happiness, with the value); a Shop
   row: Food (price), Water (price), Treat (price in gems), each with a "this cat / all cats" toggle, sending
   `storyAction('buy', {item, target: <index>|'all'})`; a Wake button only when the picked cat is asleep
   (`storyAction('wake', {cat})`); `notice` as a one-line message. In Story the Follow/Roam/Sleep buttons
   (`panel.html` ~349-361, `setForCat`) do not write `settings.extraCats` or `settings.mode`; they send
   `storyAction('mode', {cat, mode})` and highlight `cats[picked].mode` (Follow only for cat 0).
   Check: `bun tools/story/panel-check.mjs` (bars show the picked cat's values; Wake hidden for an awake cat; Buy
   sends the right payload; with cat 1 picked, the Sleep button sends exactly one `mode {cat:1, mode:'sleep'}` and no
   `updateConfig`; the sandbox fixture still sends `updateConfig`).
5. Hidden in Story: the 22 coat buttons (:239-263), per-cat scale (:270-275), "+1 more cat" (:338), "Remove extras"
   (:339), pet kind and VRM selects (:329, :333). Kept: cat picker, Follow/Roam/Sleep mode (Sleep = a manual nap;
   extras offer Roam/Sleep only, as today), size digits, fps, renderer, checkboxes, monitor, update, quit.
   Check: `bun tools/story/panel-check.mjs` (each hidden control has `hidden` in the story fixture and none in the
   sandbox fixture).
6. Reset data (bottom of the Story view, and in the error view): the first click shows inline "Delete all story
   progress (cats, cash, gems)? Sandbox is not affected." with Delete / Cancel; Delete sends
   `storyAction('reset', {})`.
   Check: `bun tools/story/panel-check.mjs` (one click sends nothing; the second step sends one `reset`).

`panel-check.mjs` is one small script: it extracts the inline `<script>` of `panel.html`, runs it in `node:vm` with a
minimal DOM stub (getElementById over the parsed ids, classList, hidden, textContent, onclick), a recording
`panelAPI`, and each fixture; it also fails when the script references an element id missing from the HTML. No new
npm dependency (D9).

## Rollback

Revert the lane's commits; the panel returns to today's page (the `story` state key is ignored by old code).
