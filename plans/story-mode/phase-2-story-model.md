# Phase 2: Story model, save file, coat mixing, protocol codec (lane model)

Lane: model
Depends-on: 1
AI wall-clock: 4 h
Owns: `rust/story-model/src/`
Creates: `rust/story-model/src/model.rs`, `rust/story-model/src/balance.rs`, `rust/story-model/src/save.rs`, `rust/story-model/src/coatmix.rs`, `rust/story-model/src/proto.rs`, `rust/story-model/src/tests.rs`, `rust/tests/accept-story-model.sh`
Accept: `bash rust/tests/accept-story-model.sh`
AX: n/a because the script is a test wrapper only

## Goal

The whole rule set of Story mode as a pure, seeded, unit-testable Rust library crate used by the main process (D2). No I/O except
`save.rs`; no threads; no clock reads (the caller passes `now_unix_ms`). Every number comes from `balance.rs` (the
table in `README.md` § Balance, copied once into constants; the README is the design record, the constants are the
runtime SSOT). The crate is `rust/story-model` (no GUI dependency, phase 1 step 5). Phase 1 leaves `rust/story-model/src/lib.rs` with the C3 types and `unimplemented!` bodies; this phase fills
them and never changes a type definition (a contract change goes to the Owner).

## Steps and checks

1. `balance.rs`: every constant of README § Balance, one `pub const` each, grouped by need, pickups, shop,
   breeding, kittens, offline. No literal numbers in `model.rs`.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::balance_sane` (the breeding
   event chance stays below 0.05 at happiness 100; the pity table ends at 1.0 on attempt 10).
2. `model.rs` `Story::step(dt_s)`: drains food, water, sleep at the awake or asleep rate per cat; moves happiness
   toward its target; forces sleep when sleep reaches 0 (outside the wake grace); auto-wakes at 100 back to the
   user's mode; sets the 0.6 speed flag while food or water is 0. Emits `StoryOut` only for changes (slept, woke, a
   need crossed 20 downward, speed flag changed, kitten scale moved by >= 0.05), never a per-tick copy.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::needs_drain` (1 h awake drains
   food by exactly `FOOD_DRAIN_AWAKE_PER_H`; sleep 0 forces sleep; a wake at sleep 3 sets the 5-minute grace).
3. Pickups: next spawn uniform 180-360 s; kind roll (cash 85 %, gem 15 %); value roll; at most 3 live; ids from the
   saved monotonic `next_pickup_id`, so an id is never reused, not even after a restart; catcher roll per awake cat
   (`catch_chance(h)`, index order, first hit). Outcomes `Caught{by: User|Cat(i)}` and `Expired` credit once; a second
   event for the same id, or an event for an unknown id, is ignored with a log line. `clear()` and
   `on_overlay_restart()` drop the live list uncredited; a live pickup with no event after 60 s is dropped too.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::pickups_credit_once`
4. Shop: `buy_and_feed(target: Cat(i)|All, Food|Water|Treat)` checks the total price (price x cats fed), refuses with
   `ShopError::NotEnough` (no partial purchase), clamps needs at 100.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::shop_refuses_when_poor`
5. Interactions: `on_event(Act{kind, cats})` applies cost and gain per README § Balance with the per-cat 60 s
   cooldown.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::interaction_cooldown`
6. Breeding: a check every 600 s of model time; eligibility (one male + one female, adult, awake, thresholds); event
   chance from the pair's happiness; success from the global pity counter (`min(1, 0.10 x (pity + 1))`, reset to 0 on
   success); kitten sex 50/50, type from father or mother 50/50, colour father 40 % / mother 40 % / blend 20 %;
   appended at the end of `cats` (D8).
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::pity_reaches_certain_on_tenth`
   (9 forced failed attempts with a fixed seed, the 10th succeeds whatever the roll, the counter resets to 0).
7. `coatmix.rs` `blend(a, b)`: per colour field of C4, parse `#RRGGBB` or `rgba(r,g,b,a)`, average each channel and
   alpha, write `rgba(...)`; the result is a `CoatSpec` with an inline palette. A field only one parent has (8 coats
   lack `shadeTop`, `shadeBot`, `innerEar`, `nose`, `blush`) is omitted from the blend and emitted as `null` (C4).
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::blend_is_midpoint`
8. Offline catch-up: `Story::resume(now)` applies the asleep rates for `min(now - saved_at, 8 h)`, never pickups or
   breeding; a clock that went backwards counts as 0.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::offline_capped`
9. `save.rs`: `load(dir) -> Result<Option<Story>, SaveError>` (`None` = no file); `save(dir, &Story)` writes
   `story.json.tmp`, `sync_all`, renames over `story.json`; a parse error or `version > 1` returns `SaveError` with
   the path and the serde message and leaves the bytes untouched. `reset(dir)` deletes `story.json` and
   `story.json.tmp`, except that a file which failed to load is renamed to `story.json.corrupt-<unix ms>` instead.
   Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::save_roundtrip_corrupt_reset`
   (round trip in a temp dir; a truncated file gives `SaveError` and is byte-identical afterwards; reset of a good
   file removes it; reset of the corrupt file leaves one `story.json.corrupt-*` with the original bytes).
10. `proto.rs`: encode the C2 commands (`c` story fields, `a storyItem`, `a storyClear`) and decode the `pickup` and
    `act` lines into `StoryEvent`; `story_wire.rs` (phase 6) only calls these.
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::fixture_roundtrip` (every `in`
    line of `rust/cat-engine/tests/fixtures/story-protocol.jsonl` is produced by the encoder equal as parsed JSON (key order and spacing ignored), with extra-cat `scale` = factor x the `settings.scale` argument; every `out`
    line decodes).

11. Per-cat mode: `Story::set_user_mode(cat, mode) -> Result<(), String>` stores `StoryCat.user_mode`; extras accept
    `roam|sleep` only, cat 0 also `follow`; an unknown cat or mode is an `Err`. `proto` sends cat 0's `user_mode` as
    the top-level `mode` and the extras' as `extraCats[].mode` (forced sleep overrides it, as in C2).
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::user_mode_setter` (cat 0 follow
    appears as config `mode:"follow"`; extra 1 `follow` is refused; extra 1 `sleep` appears in `extraCats[0].mode`).

12. Start state and data: `Story::new(seed, now)` gives 60 cash, 2 gems, pity 0, no cats until `onboard`, and the first
    pickup and breed times; `Story::parts()` parses `story-parts.json` (`include_str!`, phase 1 step 6) into the type
    and colour lists the panel and `onboard` use.
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::new_start_values` (60/2/0; `parts()`
    has 10 types and every colour has the 7 field keys).
13. `onboard(picks)` and `wake(cat)`: `onboard` needs exactly one Male and one Female, types and colours from
    `parts()`, and works once (a second call is `Err`, so type, colour and sex stay locked until `reset`); starters
    get 80/80/80/70 and `starter: true`. `wake` clears `asleep` and sets the 5-minute wake grace.
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::onboard_and_wake` (2 males, 0 cats, an
    unknown type and a second onboard are each `Err`; a valid pick gives two starters at 80/80/80/70; wake on a cat
    at sleep 3 keeps it awake for 5 minutes).
14. Effective sleep: `StoryCat::effective_sleep() = asleep || user_mode == "sleep"`. Needs drain at the asleep
    rates, the cat is never a catcher or breeding-eligible, and the panel's `cats[].asleep` is this value (so Wake
    shows for a manual nap). `wake` on a manual sleeper sets `user_mode` to `roam` (cat 0: `follow`).
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::manual_sleep_counts` (a cat with
    `user_mode:"sleep"` drains at the asleep rate, is skipped by the catcher roll and the breeding check, and Wake
    returns it to roam).
15. Kittens and chances: kitten inheritance (father/mother/mix), growth, and both chances rise with happiness.
    Check: `cargo test --manifest-path rust/Cargo.toml -p story-model tests::kitten_` (fixed seed, 3000 births:
    colour father/mother/mix within 3 points of 40/40/20, type father/mother within 3 points of 50/50, scale 0.55 at
    birth; at 23 h a kitten is not breed-eligible, at 24 h it is adult and eligible) and
    `tests::chances_monotonic` (`catch_chance` 5 % to 35 % and the breed event chance 1 % to 4 % never decrease
    from happiness 0 to 100).

`accept-story-model.sh` runs `cargo test -p story-model` once (all of the above) and exits with its code.

## Rollback

All code is inside `rust/story-model/src/`; reverting the lane's commits leaves the phase-1 stubs, which compile.
