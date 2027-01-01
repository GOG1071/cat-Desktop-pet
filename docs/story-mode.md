# Story mode

Cat Cursor Pet has two modes. **Sandbox** is the app as it always was. **Story** adds a small game layer: needs, cash and
gems that fall from the top of the screen, a shop, and rare breeding. Switch with the two pills at the top of the quick panel.

**Availability:** Story mode needs the Linux native renderer for now (the default on Wayland). On Windows, macOS, X11 and the
WebKit/GTK3 fallbacks the Story pill is disabled with a reason; nothing half-works. A `gameMode: story` setting on such a
machine runs the Sandbox cats and leaves `story.json` untouched.

## Playing

1. **Pick two starters** once: each has a type, a colour and a sex (one male, one female). You cannot change them unless you
   reset the story data.
2. **Catch pickups.** Cash and gems fall about every 3 to 6 minutes. Click one yourself, or a happy cat may run and catch it.
   An uncaught pickup lies 10 s, fades, and is lost.
3. **Keep cats fed.** Food, water and sleep drain over time; buy food and water in the panel shop. A cat at 0 sleep naps by
   itself and wakes at 100 (or press Wake). Starving or thirsty cats move slower and lose happiness fast. Nothing dies.
4. **Interact.** Cats greeting, playing or napping together, and clicks and drags on a cat, raise happiness and cost a little food,
   water and sleep.
5. **Breeding is rare.** Every 10 minutes one eligible male and female pair may try (1 to 4 % chance, higher with happy cats).
   Each try succeeds with 10 %, 20 %, ... and on the 10th try for certain. A kitten looks like the father, the mother or a
   mix, and grows to full size in 24 hours.
6. **Reset data** (bottom of the Story panel, two clicks) deletes the story progress. Sandbox is not affected.

In Story the coat buttons, per-cat size, "+1 more cat", tray "Change coat / Add another cat / Remove extra cats" and the
hotkeys 6 (next coat) and 7 (next mode) are off: the Story rules own the cat list. There is no cat limit; the panel warns above 20.

## Balance

All needs run 0 to 100. Times are wall-clock while the app runs. Every number lives once in `rust/story-model/src/balance.rs`.

| Need | Awake | Asleep |
|---|---|---|
| Food | -8 / h | -3 / h |
| Water | -12 / h | -4 / h |
| Sleep | -10 / h | +25 / h |
| Happiness | drifts to 0.35 food + 0.35 water + 0.30 sleep at 8 / h | same |

| Rule | Value |
|---|---|
| Start | 60 cash, 2 gems, each starter at food, water, sleep 80 and happiness 70 |
| Starving (food or water 0) | happiness target 0 at 25 / h, speed x0.6, no breeding |
| Pickups | every 180 to 360 s; cash 85 % (3 to 10), gem 15 % (1 to 2); at most 3 live |
| Cat catches | 5 % + 30 % x happiness / 100 per pickup, awake cats in order |
| Shop | Food 15 cash (+40 food), Water 8 cash (+40 water), Treat 1 gem (food and water to 100, happiness +15) |
| Social act | each cat: food -1, water -2, sleep -2, happiness +4 (at most one per 60 s) |
| Nap together | happiness +3 |
| Click or drag on a cat | food -0.5, water -1, sleep -1, happiness +3 |
| Breeding pair | male + female, adult, awake, food and water >= 40, sleep >= 30, happiness >= 60 |
| Breeding chance | check every 600 s; 1 % + 3 % x clamp((avg happiness - 60) / 40, 0, 1); then pity 10 % x (tries + 1) |
| Kitten | scale 0.55 at birth, 1.0 at 24 h; colour: father 40 %, mother 40 %, blend 20 % |
| Offline | asleep rates for up to 8 h; no pickups or breeding while away |

## Files and testing

- Save: `<data dir>/story.json` (atomic write; a corrupt or newer file is shown as an error in the panel and never overwritten;
  Reset renames it to `story.json.corrupt-<ms>`). The only Story key in `settings.json` is `gameMode`.
- `--story-speed N` (test aid): N seconds of story time per second, a fresh onboarding with the pity counter at 9, and no saves.
- Design and protocol: `plans/story-mode/` (`contract.md`). Tests: `bash rust/tests/accept-story.sh`.
