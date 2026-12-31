# Android floating overlay pet

## What and why

1. An Android app that shows the Cat Cursor Pet cats walking on top of every other app, the phone version of the desktop overlay.
2. For people who run the desktop pet and want the same cats on their phone (sideload APK now, a Play-ready AAB for later).
3. The user asked for it (2026-12-31: "add an android build pipeline too", choice "Floating overlay pet"); the Rust cat engine now makes it possible without a second copy of the cat logic.

Plan: `plans/android-overlay-pet/plan.md`; contract (every number and rule below in full): `plans/android-overlay-pet/contract.md`.

## What the user sees and does

1. **Install.** The user installs `CatCursorPet-Android-<version>.apk` from the GitHub release page and opens "Cat Cursor Pet".
2. **First start, no overlay permission.** The settings screen opens with a yellow card at the top:
   title "Let the cats walk over your apps", text "Cat Cursor Pet needs "Display over other apps" to show cats on top of other apps.", button "Allow".
   "Start cats" is greyed out under the card.
3. **Allow.** Tapping "Allow" opens Android's own "Display over other apps" page for this app (the route Play requires). The user turns the switch on and goes back. The card disappears; "Start cats" turns green.
   If the user comes back without turning it on, the card stays and its text adds: "The switch is still off."
4. **Notifications (Android 13 and later).** On the first "Start cats" tap, Android asks "Allow Cat Cursor Pet to send you notifications?".
   Allow: the notification below appears. Don't allow: the cats still start; the settings screen shows under the button "Without notifications you stop the cats here, not from the notification shade."
5. **Cats start.** The main cat appears near the bottom of the screen and starts roaming. The app can be left; the cats stay over the home screen and every other app.
   A notification "Cats are out" stays in the shade with three buttons: "Play", "Hide" (becomes "Show" while hidden), "Stop".
6. **Touching the cats.** Touches anywhere outside a cat's or a yarn ball's box go to the app underneath as if the cats were not there. A touch inside that box (its transparent corners too) goes to the cat, never to the app below.
   - Tap a cat: it reacts (the desktop click reaction).
   - Drag from a cat: the cats follow the finger while it moves, then go back to the chosen behaviour 3 s after it is lifted.
   - Long-press a cat: it purrs.
   - Drag the yarn ball: the cats chase the finger while it moves and keep playing with the ball after it is let go.
   - Long-press the yarn ball: the ball is tossed (the desktop right-click toss).
7. **Play mode.** "Play" in the notification (or a double tap on a cat) covers the screen with an invisible layer: now the cats follow the finger anywhere on the screen, and the app underneath gets no touches.
   A dark chip "Stop playing" shows at the bottom. Play mode ends on that chip or after 8 seconds with no touch; then touches go to the apps again.
8. **Hide / Show.** "Hide" removes the cats from the screen but keeps the app running; "Show" brings them back where they were.
9. **Stop.** "Stop" (notification) or "Stop cats" (settings screen) removes the cats and the notification.
10. **Screen off.** With the screen off the cats freeze and use no CPU; they continue when the phone is unlocked.
11. **Rotation.** Turning the phone keeps every cat on screen (cats outside the new edges walk back in).
12. **Settings** (change applies at once while the cats are out): Coat, Size (0.35, 0.5, 0.65, 0.85, 1), Behaviour (Roam, Follow, Sleep), Extra cats (+1, Clear, up to the limit), Yarn ball, React to taps, Sound, Volume, Outline, Shadow, Frame rate (15, 30, 60).
    "Follow" on a phone means: the cats follow the last place the finger touched a cat or the yarn.
    Defaults on a phone: Behaviour Roam (the desktop default is Follow), Size 0.5, Frame rate 30; every other setting starts as on the desktop.
13. **Sound.** Meows, purrs and the yarn sounds are the desktop's original sounds. If the phone cannot open audio, the Sound row reads "Sound unavailable on this phone".
14. **Errors.** If the cat engine fails, the cats are removed and the notification reads "Cats stopped: <reason>. Open the app to start again." If Android closes the app to free memory, the cats are gone until the user taps "Start cats" again (no automatic restart).

## Pictures

- `images/overlay-wireframe.svg`: wireframe (made for this pack) of cats over another app: the touchable cat and yarn windows, the "Stop playing" chip, the notification with its three buttons.
- `images/settings-wireframe.svg`: wireframe (made for this pack) of the settings screen with the permission card.
- How the cats look: the desktop captures `docs/preview.png` and `docs/multi-cats.gif` (same engine, same coats). The desktop settings panel this mirrors: `docs/panel.png`, controls in `electron/panel.html:264-336`.

## Numbers

- Minimum Android 8.0 (API 26): first version with the overlay window type the app needs (developer.android.com, `TYPE_APPLICATION_OVERLAY`).
- Target API 36: Play's requirement for new apps and updates since 2026-08-31 (support.google.com/googleplay/android-developer/answer/11926878, retrieved 2026-12-31).
- Long press 500 ms, provisional (own estimate, matches Android's usual long-press timeout). Touch slop and double-tap time: the phone's own system values.
- Play mode ends after 8 s without a touch, provisional (own estimate, no source found).
- After a drag ends, "follow" lasts 3 s before the cats go back to the chosen behaviour, provisional (own estimate, no source found).
- Default size 0.5 on a phone, provisional (own estimate: the desktop default 0.85 draws a cat about half a phone's width; desktop cat box 260 px wide, `rust/cat-engine/src/contract.rs:24`).
- Default frame rate 30 fps (the desktop default, `rust/src/config.rs`, `max_fps: 30`); 15 fps while battery saver is on, provisional (own estimate).
- CPU budget for the cats: 10 ms per frame at 30 fps on the test phone, provisional (own estimate); the real cost is measured in plan phase 1 before any app code.
- Extra cats limit: set from the phase 1 measurement, at most 3 (provisional until then).
- APK size: 6 to 16 MB, provisional (own estimate, two CPU types).
- Price: free; no ads, no purchases.

## Research

- Similar product: "Shimeji" on Google Play (https://play.google.com/store/apps/details?id=com.digitalcosmos.shimeji, retrieved 2026-12-31): "Desktop pets for your phone! Cute anime pets & cats walk and climb on your apps". It uses the same "Display over other apps" permission and a notification to control the pets.
- Android rule that shapes the design: since Android 12 a touch is blocked when it passes through another app's visible overlay that is more than 80% opaque (developer.android.com/about/versions/12/behavior-changes-all, retrieved 2026-12-31). So each cat gets its own small window instead of one full-screen layer, and touches outside the cats reach the app below.
- Android also never shows an app the touches made in other apps, so following the finger everywhere is only possible in play mode, where the cats' layer takes the touches.
- Reused from this repo: the cat engine (`rust/cat-engine`: behaviour, drawing, coats), the desktop sound mixer and the original sounds (`rust/overlay-native/src/audio/`, `rust/cat-engine/assets/sounds/`), the release workflow (`.github/workflows/release.yml`). Full list: the plan's Reuse Ledger.

## Not included

- Cats following the finger over other apps outside play mode (Android does not allow it).
- Publishing to Google Play (the AAB is built and attached to the release; uploading it is a separate owner step).
- VRM pets, hotkeys, monitor choice, renderer choice, cursor offset, scroll and shake reactions, click ripples, toasts.
- Starting by itself after the phone restarts.
- iOS, Android TV, Wear OS, special tablet or foldable layouts, 32-bit phones.

## Acceptance list

1. With the overlay permission off, the settings screen shows the card with the exact words of step 2 and "Start cats" is disabled.
2. "Allow" opens the system "Display over other apps" page for `com.catcursorpet.app`.
3. After "Start cats", at least one cat is drawn over the home screen and over another app, and the "Cats are out" notification shows "Play", "Hide", "Stop".
4. A tap 300 px away from every cat reaches the app underneath (e.g. opens a home-screen icon).
5. A tap on a cat makes it react; a long-press makes it purr.
6. Dragging the yarn ball moves it with the finger and the cat chases it; a long-press on the ball tosses it.
7. "Play" makes the cats follow the finger anywhere; the "Stop playing" chip shows; 8 s without a touch ends play mode and touches reach the app again.
8. "Hide" removes the cats, "Show" brings them back, "Stop" removes cats and notification.
9. With the screen off, a debug build logs no `catpet: frame n=` line; the lines resume after unlock.
10. After rotating the phone every cat is inside the screen within 2 s.
11. Every setting in step 12 changes the running cats without a restart; no desktop-only setting is shown.
12. Sounds play with Sound on and stop with Sound off; Volume changes loudness.
13. One roaming cat stays within the CPU budget in Numbers on the test phone (measured, number recorded).
14. A `vMAJOR.MINOR.PATCH` tag release carries `CatCursorPet-Android-<versionName>.apk` and `.aab`, signed with the upload key whose fingerprint is in `android/ci/upload-cert.sha256`, with versionCode `MAJOR*1000000 + MINOR*1000 + PATCH` (contract A9). A pre-release tag such as `v2.3.0-rc1` fails the release with a message naming the tag.

## Open questions

- Which phone is the test phone for the budget? Suggested answer, used: the first GenPlay cloud phone leased in plan phase 1, model and Android version written into `plans/android-overlay-pet/progress/1-bench.md`.
- Should the cats appear over the lock screen? Suggested answer, used: no (overlay windows do not show there; nothing extra is built).
- Should play mode also start from a double tap on a cat? Suggested answer, used: yes, as in step 7.
- Should the APK and a later Play install be signed the same? Suggested answer, used: yes, the plan's deferred decision 5 (upload our own key as the Play app signing key).
