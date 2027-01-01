# Story mode contract (rev 1)

Owner: plan author; phase 1 writes the stubs, lanes 2-5 code against them and never edit them. A lane that needs a
change stops and reports it (README § Decision register).
Test: `rust/overlay-native/tests/protocol_test.rs` (ready line with caps) plus the shared fixture
`rust/cat-engine/tests/fixtures/story-protocol.jsonl`, read by both `rust/cat-engine/tests/story_engine.rs` (engine
side) and `rust/story-model/src/tests.rs` (main side). A shape change that is not made in the fixture fails one of them.

## C1. Where things live

| Part | Crate / file | Notes |
|---|---|---|
| Rules, balance, save, protocol codec | `rust/story-model/` (lib crate `story-model`, no GUI deps, used by main; all desktop platforms) | pure model, seeded, no clock reads |
| Glue (clock, save cadence, IPC) | `rust/src/story_wire.rs` | no rules |
| On-screen parts | `rust/cat-engine` (behaviour + render), drawn by `rust/overlay-native` | Linux native renderer only (D1) |
| Panel UI | `electron/panel.html` (loaded by the Rust app via `rust/src/assets.rs`) | one page for every platform |
| JS engine (`www/`) | untouched except the cat cap | Story stays unavailable there (C5) |

## C2. Protocol (main <-> `CatCursorPetNative`), additive only

Framing is unchanged: one line per message, main -> helper on stdin (`rust/src/overlay.rs:279`, parsed by
`rust/overlay-native/src/protocol.rs:34`), helper -> main as one JSON object per stdout line (`host/state.rs:109-112`).
No new `Cmd` variant: everything rides the existing `c <json>` and `a <json>` envelopes.

### Main -> helper

1. `c {"silent":true,"config":{...}}` with Story fields, present only in Story mode (a Sandbox config has none of
   them, so Sandbox input to the engine is unchanged):
   - `"story": true` turns on Story behaviour in `World` (catching, pickups, events). Absent or false = off.
   - `"coatSpec": {"base":"<coat key>","palette":{"<field>":"<css colour>",...}}` for cat 0 (the main cat), plus
     `"speed": <f64>` at top level.
   - `"extraCats": [{"coat":"<base key>","mode":"roam|sleep","scale":<f64>,"spec":{...same shape...},"speed":<f64>}]`
     for cats 1..n. `coat` stays the base key so an older reader still draws something sane.
   - `scale` is ABSOLUTE in the engine (`host.rs:185`: a value `> 0.2` is used as is, else `settings.scale`; the main cat
     uses `settings.scale`, default 0.85). Story sends `scale = factor x settings.scale` for every extra cat, with
     `factor` 1.0 for grown cats and 0.55 to 1.0 for a kitten (`StoryCat` keeps the factor, never the product), built
     in `proto` from the `settings.scale` that `push_overlay_config` passes in.
   - `speed` is a movement multiplier: 1.0 normal, 0.6 while starving or thirsty (README § Balance).
   - Forced sleep and wake are the ordinary `mode` values (`sleep`, or back to the user's mode); cat 0 uses the
     top-level `mode`, extras their own (Roam or Sleep, as today).
   - Identity is the index: engine pet `i` == story cat `i` (cat 0 = main cat). While `story` is on the engine never
     drops an entry (an unknown base draws the default coat and logs), and Story cats are only appended (kittens) or
     all removed (Reset data), so indexes are stable for the life of a save.
2. `a {"action":"storyItem","payload":{"id":<u32>,"kind":"cash"|"gem","x":<0..1 of surface width>,"catcher":<cat index>|null}}`
   spawns one pickup at the top edge. `catcher` is the cat the model picked to go for it, null = only the user can
   take it. Ids are unique for the life of a save (saved monotonic counter); a spawn with a live id is ignored.
3. `a {"action":"storyClear","payload":null}` removes every pickup, with no events (mode switch, reset).
4. Toasts use the existing `a {"action":"toast","payload":{"text":...}}` (`behaviour/host.rs:339-341`).

### Helper -> main (stdout JSON)

- `{"t":"ready","caps":["story"]}`: the existing ready line gains `caps`. Main replaces its stored caps on every
  `ready` and enables Story only when they contain `"story"` (C5). `overlay-gtk4` and the wry/JS page send
  `{"t":"ready"}` with no `caps`, so Story stays off there.
- `{"t":"pickup","id":<u32>,"ev":"caught","by":"user"}`, `{"t":"pickup","id":<u32>,"ev":"caught","by":<cat index>}`,
  `{"t":"pickup","id":<u32>,"ev":"expired"}`: at most one per spawned id. None is sent for a cleared pickup or one
  lost in a helper restart; the model drops those itself (`clear`, `on_overlay_restart`, 60 s timeout) and ignores
  any duplicate or unknown id.
- `{"t":"act","kind":"greet|play|chase|pounce|steal|nap|drag|poke","cats":[<i>,...]}` (`<i>` is the pet INDEX: the engine maps its internal pet ids with `pidx`, phase 3 step 5): one per social act at its
  start (`social.rs` `add_act`) and per user grab (`drag`) or click reaction (`poke`) on a cat. Only while
  `"story": true`. The engine hands them to the host in `StepOut.story_out` (phase 1 step 8); the host writes them.
  User sources are cat 0 in Follow (press = `poke`, drag = `drag`) and yarn play on any cat (swat = `poke`, grab =
  `drag`); there are no others.
- The existing `{"t":"yarn",...,"balls":[[x,y,r],...]}` message gains `"pickups":[[x,y,r],...]` (surface-local px),
  sent even when yarn is off, so main adds the pickup circles to the input shape (`y` line) on Linux and to the
  hitboxes elsewhere.

### Input path for a pickup click (Linux native)

Main sends the input shape with the `y` line (`overlay.rs:109-114`); the helper window receives the press itself and
forwards `d:btn,x,y,2` (`overlay-native/src/protocol.rs:104`) to `fast_down`, which hit-tests pickups before yarn and
before any cat press. The evdev hook in the main process (`rust/src/input_hook.rs:709-716`) sees the same press: when
`is_on_yarn(x, y)` is true it sets `YARN_PRESS` instead of emitting `MouseDown`, and `is_on_yarn` is fed by
`set_yarn_hitboxes`. Phase 6 step 4 therefore adds the pickup circles to `set_yarn_hitboxes` as well as the `y` shape,
so the hook cannot poke a cat through a pickup. (Windows and macOS withhold the same way: `:112,132`, `:369,389`.)

### Fixture

`rust/cat-engine/tests/fixtures/story-protocol.jsonl`: one JSON object per line, `{"dir":"in"|"out","line":"..."}`,
covering every message above at least once. Engine test: feeds the `in` lines to `World`, drives a seeded scenario,
and checks each emitted line parses to one of the `out` shapes. Main test: `story::proto` encodes the same commands
equal (as parsed JSON, key order and spacing ignored) to the `in` lines and decodes every `out` line into `StoryEvent`.

## C3. Main-side types (`rust/story-model/src/lib.rs`, written by phase 1 as stubs)

```
Sex { Male, Female }
CoatSpec { base: String, palette: BTreeMap<String, Option<String>> } // serde camelCase, as in C2; None = null
Needs { food: f32, water: f32, sleep: f32, happiness: f32 }         // 0..=100
StoryCat { sex, type_id: String, colour: ColourRef, spec: CoatSpec, needs, asleep: bool, user_mode: String,
           born_unix_ms: i64, starter: bool, last_interaction_ms: i64, wake_grace_until_ms: i64 }
ColourRef { Named(String) | Blend(String, String) }                 // kept for the panel label
Pickup { id: u32, kind: Currency, value: u32, catcher: Option<usize>, spawned_ms: i64 }
Currency { Cash, Gem }
Story { version: u32, cats: Vec<StoryCat>, cash: u64, gems: u64, pity: u32, rng_state: u32, saved_unix_ms: i64,
        next_pickup_ms: i64, next_breed_check_ms: i64, next_pickup_id: u32, live: Vec<Pickup> /* not saved */ }
StoryEvent { Pickup{id, outcome}, Act{kind, cats} }                  // decoded helper lines
StoryOut  { PushConfig, SpawnPickup(Pickup, x: f32), Clear, Toast(String), Save }   // what main must do after a call
```

`live` pickups are not saved: they are session-only (a closed app drops them uncredited).

## C4. Coat spec (type + colour)

- **Type** = a coat key from `rust/cat-engine/assets/coats.json` that supplies everything that is not a colour field:
  morph, pattern, styled, stripe, eyes, mouth, accents, collar, bell, patches, points, belly, bib, shrine mark, moon,
  spin, whiskers. The offered types (10, data in `rust/cat-engine/assets/story-parts.json`): Kitsune (`kitsune`),
  Mochi (`mochi`), Calico (`calico`), Ragdoll (`ragdoll`), Shorthair (`shorthair`), Galaxy (`galaxy`), Tuxedo
  (`tuxedo`), Maine Coon (`mainecoon`), Tabby (`silvertabby`), Plain (`black`). Grouped by the `pattern` of the 22
  coats (kitsune+goldkitsune, mochi+sakura, calico+tortie, ragdoll+siamese, shorthair+russianblue, galaxy+aurora,
  tuxedo+gingertux; 8 coats have no pattern).
- **Colour** = the fur palette, exactly these fields (JSON names): `fur`, `rim`, `shadeTop`, `shadeBot`, `innerEar`,
  `nose`, `blush`. 8 of the 22 coats (mainecoon, silvertabby, chocolate, black, orange, white, grey, cream) have no
  `shadeTop`, `shadeBot`, `innerEar`, `nose` or `blush`; for them the palette holds `null` for that field. The offered colours are the palettes of all 22 coats, labelled with the coat's label, identical
  palettes listed once.
- `spec.palette` carries all 7 keys explicitly (named or blended), so the engine never needs the colour list. A
  `null` value means REMOVE that key from the merged coat object (so the type's own `shadeTop` etc. does not show
  through on another fur); a string replaces it. Blend: a field only one parent has is `null` in the blend.
- Engine resolution: merge the JSON object of `coats.json[base]` with `palette`, parse with the existing
  `Coat::from_json` (`render/coat.rs:100`), register under `spec:<16 hex of FNV-1a over the canonical JSON>`, and
  `coat(name)` finds registered keys too. `Col::parse` and `Coat::from_json` panic on bad input, so `register_spec` first runs a
  fallible validation (phase 4 step 2b: base known, each value `null` or parseable, required colours still present).
  An unknown base or an unparsable colour is refused with a `log` line and the cat draws `base` (or the default
  coat); never a silent substitution. `World`'s `coat_known` check rejects `spec:` keys, so entries with a `spec`
  skip it (phase 3 step 1).
- Sandbox keeps using plain coat names; the 22 coat buttons are unchanged.
- Blend (main side, `coatmix.rs`): per field, parse `#RRGGBB` or `rgba(r,g,b,a)`, average each channel and alpha,
  write back as `rgba(...)`.

## C5. Availability

Story mode is offered only when the latest `ready` line of the running overlay had `caps` containing `"story"`. Today
that is the Linux native helper only. Elsewhere (Windows, macOS, the Linux WebKit/GTK3 fallbacks, X11) the panel shows
the Story pill disabled with the text "Story mode needs the Native renderer. It comes to this platform in a later
update." If `gameMode` is `story` but the caps are missing, the app runs the Sandbox cats, does not step or save the
story, and shows that text; `story.json` is untouched. Before the first `ready`, Story is pending (no step, no save).
Android (separate app, `android/native`) gets no Story UI.

## C6. Save file

`<data_dir>/story.json` (same folder as `settings.json`, `config.rs:253-297`). Pretty JSON of `Story` minus `live`,
`"version": 1`. Write = `story.json.tmp` + `sync_all` + rename. Skipped under `--multi` and `--story-speed` like
settings. Reset data deletes `story.json` and `story.json.tmp`; the Sandbox cats and every other setting in `settings.json` are untouched. Story data never goes into `settings.json`; the only Story key there is `gameMode`, written on a mode switch and omitted while `sandbox`. A
file that fails to parse, or has `version > 1`, is an error shown in the panel with its path and is never overwritten;
Reset data on that state renames it to `story.json.corrupt-<unix ms>` (kept for a bug report) instead of deleting it.
