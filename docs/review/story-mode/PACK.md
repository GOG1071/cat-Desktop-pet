# Story mode

## What and why

1. A second way to play with the desktop cats: today's free play becomes "Sandbox", and a new "Story" mode adds a small pet game (two starter cats, needs, falling coins and gems, a shop, rare kittens).
2. For people who keep the cats running all day and want a reason to come back to them, without losing today's free controls.
3. The user asked for it (2027-01-01: rename the current behaviour to Sandbox, add a Story mode with currencies, needs and breeding). The Linux native renderer now draws the cats in Rust, so the game layer can be built once in the Rust app and drawn there first.

Plan: `plans/story-mode/README.md`; contract (every message, type and save rule in full): `plans/story-mode/contract.md`.

## What the user sees and does

1. **Mode switch.** At the top of the quick panel there are two pills, "Sandbox" and "Story". Sandbox is selected for every existing user; it shows exactly today's controls.
2. **Story not available.** On Windows, macOS, or Linux when the cats are not drawn by the Native renderer, the "Story" pill is greyed out and under it reads: "Story mode needs the Native renderer. It comes to this platform in a later update." Nothing else changes.
3. **First time in Story (onboarding).** Tapping "Story" shows two cards, "Cat 1" and "Cat 2". Each card has:
   - "Type": Kitsune, Mochi, Calico, Ragdoll, Shorthair, Galaxy, Tuxedo, Maine Coon, Tabby, Plain.
   - "Colour": a swatch and the colour's name, taken from today's 22 coats (for example "Black", "Orange Tabby", "Snow White", "Smoke Grey", "Cream").
   - A "Male" / "Female" toggle. The two cards always hold one male and one female: picking "Male" on one card sets "Female" on the other.
   - A "Confirm" button under both cards.
4. **Confirm step.** "Confirm" replaces the button row with the text "These can't be changed later unless you reset story data. Start?" and two buttons, "Start" and "Back". "Back" returns to the cards with the picks kept.
5. **Story starts.** After "Start" the two cats appear on screen with the picked looks. Cat 1 follows the cursor, Cat 2 roams (the user can change each cat's mode in the panel as today; in Story this changes that Story cat, not the Sandbox settings, and hotkeys 6 and 7 do nothing). The panel now shows the Story view.
6. **Story view.** From top to bottom:
   - Counters: "Cash 60" and "Gems 2" (the starting amounts).
   - The cat picker (the existing dropdown with prev/next), listing "Cat 1 ♂", "Cat 2 ♀", and later "Kitten 3 ♀ (kitten, 40%)".
   - Four bars for the picked cat, each with its value: "Food 80", "Water 80", "Sleep 80", "Happiness 70".
   - Shop row: "Food (15 cash)", "Water (8 cash)", "Treat (1 gem)", each with a "This cat / All cats" toggle.
   - A "Wake" button, shown only when the picked cat is asleep.
   - "Reset data" at the bottom.
   - Hidden in Story: the 22 coat buttons, the per-cat size, "+1 more cat", "Remove extras", the pet kind and VRM pickers. The size, frame rate, renderer, sound, yarn and other options stay.
7. **Falling pickups.** Every 3 to 6 minutes a gold coin (cash) or, more rarely, a blue gem falls from the top of the screen, bounces once and lies on the ground for 10 seconds, then fades.
   - Clicking it catches it: the counter goes up by its value and a cat meows. This works with the yarn ball turned off too.
   - Sometimes a cat runs to it and pounces; then the cat caught it and the counter goes up the same way.
   - A click next to a pickup goes to the app below, as today.
8. **Needs over time.** Food, water and sleep go down while the app runs (slower while a cat sleeps). Happiness moves toward how fed, watered and rested the cat is. When a need drops below 20, a toast says "Cat 2 is hungry" (or "thirsty", "sleepy"), once.
9. **Feeding.** "Food" with "This cat" takes 15 cash and adds 40 food to the picked cat; with "All cats" it takes 15 cash per cat. "Treat" takes 1 gem and fills food and water and adds 15 happiness. Without enough money nothing is bought and the panel shows "Not enough cash" (or "Not enough gems").
10. **Sleep.** A cat whose sleep reaches 0 lies down and sleeps by itself; it wakes by itself when rested (about 4 hours). "Wake" wakes it at once. The mode button "Sleep" still puts a cat to sleep by hand.
11. **Play costs and pays.** When two cats greet, play, chase, pounce or steal, or when the user drags or clicks a cat, the cats lose a little food, water and sleep and gain happiness (at most once a minute per cat). Cats still react to everything as they do today. While Cat 1 is in Follow mode, a click or drag anywhere on the desktop counts (the cat follows the cursor, so any click is a poke for it; a click on a pickup does not); the other cats earn this happiness through the yarn ball (grab or swat it) and through playing with each other. A cat set to Roam or Sleep ignores clicks, as today.
12. **Starving.** A cat at 0 food or 0 water gets unhappy fast and walks slower. It does not die or get sick; feeding it brings it back.
13. **Kittens.** Rarely, a happy, fed, awake male and female have a kitten. A toast says "A kitten was born!" and a smaller third cat appears, looking like the father, the mother, or a mix of both colours. It grows to full size over 24 hours and is then a grown cat. Failed tries show nothing.
14. **App closed.** While the app is closed the cats count as asleep, for at most 8 hours: they get a little hungrier and thirstier and more rested. No pickups fall and no kittens are born while it is closed.
15. **Reset data.** "Reset data" shows "Delete all story progress (cats, cash, gems)? Sandbox is not affected." with "Delete" and "Cancel". "Delete" removes the Story save and shows the onboarding again. Sandbox cats and settings are unchanged.
16. **Damaged save.** If the Story save cannot be read, the Story view shows "Your story save could not be read: <reason>. The file is kept at <path>." and only "Reset data". The file is never overwritten; reset renames it to `story.json.corrupt-<time>` so it can be sent in a bug report.
17. **Many cats.** In both modes, above 20 cats the panel shows under the picker: "N cats: above 20 the overlay uses noticeably more CPU." There is no cat limit.
18. **Back to Sandbox.** Tapping "Sandbox" shows today's cats and controls again; the Story cats and their progress wait in the Story save.

## Pictures

- `images/panel-wireframe.svg`: wireframe (made for this pack) of the quick panel in three states: the Sandbox/Story switch with Story unavailable, the Story onboarding with its confirm step, and the Story view with counters, need bars, shop, Wake and Reset data.
- How the cats and today's panel look: `docs/preview.png`, `docs/multi-cats.gif` and `docs/panel.png` (controls in `electron/panel.html:200-340`).
- No picture of the coin and gem yet: they are drawn in code and judged by eye in plan phase 7.

## Numbers

All Story numbers are provisional (own estimate, no source found) unless marked as the user's; each lives in one file, `rust/story-model/src/balance.rs`, so tuning is a one-file change.

- Needs are 0 to 100. Food -8 per hour awake, -3 asleep; water -12 awake, -4 asleep; sleep -10 awake, +25 asleep. Provisional (own estimate: food empty in 12.5 h, water in 8.3 h, a full rest in 4 h).
- Happiness moves 8 points per hour toward 0.35 x food + 0.35 x water + 0.30 x sleep; at 0 food or water it falls 25 per hour and the cat walks at 0.6 speed. Provisional (own estimate).
- Low-need toast at 20; wake grace 5 minutes when woken with sleep under 5. Provisional (own estimate).
- Play: cat with cat costs each food 1, water 2, sleep 2 and gives +4 happiness; napping together gives +3 and costs nothing; a user drag or click costs food 0.5, water 1, sleep 1 and gives +3; once per 60 s per cat. Provisional (own estimate).
- Pickups: one every 180 to 360 s (about 13 per hour); cash 85 % worth 3 to 10, gem 15 % worth 1 to 2; at most 3 on screen; 10 s on the ground plus a 1 s fade. Provisional (own estimate).
- Cat catch chance per pickup: 5 % + 30 % x happiness / 100 per awake cat (5 % to 35 %). Two cats at happiness 60 catch about 41 %, about 30 cash per hour. Provisional (own estimate).
- Prices: Food 15 cash for +40, Water 8 cash for +40, Treat 1 gem. One awake cat costs about 5.4 cash per hour, so two cats pay for themselves from cat catches; at happiness 60, upkeep meets cat income at about 13 to 14 cats. Provisional (own estimate).
- Start: 60 cash, 2 gems; starters at 80 food, water, sleep and 70 happiness. Provisional (own estimate).
- Breeding: a check every 10 minutes of running time, provisional (own estimate); both cats adult, awake, food and water 40 or more, sleep 30 or more, happiness 60 or more, provisional (own estimate); chance per check 1 % to 4 % by happiness, provisional (own estimate) inside the user's "under 5 %" limit. A try succeeds at 10 % x (failed tries + 1), so the 10th try always succeeds: the user's rule. One shared counter, reset after a kitten. On average 3.66 tries per kitten: about 15 h of happy running time per kitten at happiness 100, 24 h at 80, 61 h at 60 (computed from the numbers above).
- Kitten: 50/50 sex; type from father or mother 50/50; colour father 40 %, mother 40 %, mix 20 %; size 0.55 at birth, full size and able to breed at 24 h. Provisional (own estimate).
- App closed: counted as asleep for at most 8 h (8 h away costs 24 food and 32 water). Provisional (own estimate).
- CPU warning above 20 cats: the user's number. No cat limit: the user's decision.
- Price of the feature: free; no ads, no purchases, no real money anywhere in Story.

## Research

- Similar products: virtual pet games in the Tamagotchi style use the same loop of needs that drain over time, food bought with earned coins, and sleep; gacha games use a "pity" counter so a rare result is guaranteed after a set number of tries. No product page was fetched for this pack; the rules are the user's own, not copied from a product.
- Reused from this repo (the plan's Reuse Ledger has every row with `file:line`):
  - The cats themselves: Story cats are the ordinary main cat and extra cats, so following, roaming, sleeping, social play, yarn and reactions work unchanged (`rust/cat-engine/src/behaviour/host.rs`, `social.rs`).
  - The yarn ball's click path for the pickups (`rust/cat-engine/src/behaviour/host.rs:56-86`, `:501-545`; `rust/src/main.rs:870-900`).
  - The toast (`rust/cat-engine/src/render/toast.rs:180`), the coat table (`rust/cat-engine/assets/coats.json`, `render/coat.rs:165-186`), the seeded random generator (`rust/cat-engine/src/behaviour/rng.rs`), the data folder (`rust/src/config.rs:253-297`), the headless click test (`rust/overlay-native/tests/fixtures/yarn-click.sh`).
- New: the game rules, the Story save file, the coin and gem drawing, a panel script check. The studio knowledge search (7 queries) found nothing to reuse; the wider code library search was not reachable, so "new" is unverified there.

## Not included

- Story on Windows, macOS, the Linux WebKit/GTK3 fallback, X11 and Android: a later, separately planned step (the rules are already shared; only the drawing is Linux-first).
- Cat names, renaming, removing or giving away a single cat in Story (only Reset data removes cats).
- Need bars drawn next to the cats on screen (needs are in the panel only, plus the low-need toast).
- Death, illness, ageing beyond kitten to grown-up, and cat-to-cat relationships.
- Real-money purchases, ads, online accounts, cloud saves, achievements, a story script or quests.
- New sounds or image files (the coin and gem are drawn in code; catches reuse the meow).
- Making today's `settings.json` save crash-safe (a known gap, parked, not changed here).

## Acceptance list

1. An existing user's `settings.json` is byte-for-byte unchanged after the update while they stay in Sandbox, and Sandbox shows exactly today's controls.
2. Sandbox allows more than 8 cats (tested with 25) and shows the warning of step 17 above 20 cats, not at 20.
3. Sandbox cat behaviour is unchanged: all 120 recorded behaviour traces pass without re-recording.
4. Off the Native renderer (Windows, macOS, the Linux WebKit fallback) the Story pill is disabled with the exact text of step 2, and the Story save is not touched.
5. Onboarding needs one male and one female; Confirm shows the exact text of step 4; after Start the two cats are drawn with the picked type and colour; type, colour and sex cannot be changed afterwards without Reset data.
6. A pickup falls, bounces, lies 10 s and fades; a click on it adds its value once and a click beside it reaches the app below, with the yarn ball on and off.
7. A cat sent for a pickup runs to it, pounces and adds its value once; each pickup is credited at most once.
8. Food, water and sleep drain and happiness moves at the rates in Numbers (unit tests); sleep 0 puts a cat to sleep and "Wake" wakes it.
9. "Food", "Water" and "Treat" take the prices in Numbers for one cat or all cats; with too little money nothing changes and the panel says "Not enough cash" or "Not enough gems".
10. The breeding success chance goes 10 %, 20 % ... and the 10th try always makes a kitten; the counter goes back to 0 after a kitten (unit test with a fixed seed).
11. A kitten is drawn smaller, takes one parent's type and the father's, the mother's or the mixed colour, and is listed as a kitten until 24 h.
12. After the app was closed for 24 h, needs change by at most 8 hours of asleep rates.
13. A cut-off or damaged `story.json` shows the text of step 16, is never overwritten, and "Reset data" keeps it as `story.json.corrupt-<time>`.
14. "Reset data" needs the second step of step 15, deletes the Story save, shows onboarding, and leaves Sandbox cats and settings unchanged.
15. In Story, changing size, frame rate or a cat's mode in the panel keeps the Story cats on screen (never the Sandbox cats), and the Follow/Roam/Sleep buttons change only the picked Story cat.
16. The user plays the six steps of plan phase 7 on the real desktop and answers yes to each.

## Open questions

- Show needs on screen next to the cats? Suggested answer, used: no, panel bars plus a toast under 20 (keeps the drawing light).
- Breeding "pity" counter per pair or shared? Suggested answer, used: one shared counter (the same with two starters, simplest).
- What happens to needs while the app is closed? Suggested answer, used: cats count as asleep, for at most 8 hours.
- Do cats get names? Suggested answer, used: no, "Cat N" and "Kitten N".
- Can a single cat be removed in Story? Suggested answer, used: no, only Reset data (keeps the "can't change after Confirm" rule).
- Show failed breeding tries? Suggested answer, used: no, only the kitten toast.
- Do Sandbox and Story share cats? Suggested answer, used: no, each mode keeps its own cats.
