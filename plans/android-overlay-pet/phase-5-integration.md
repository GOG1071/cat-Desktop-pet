# Phase 5: Integration and device test (serial)

Lane: serial
Depends-on: 3, 4
AI wall-clock: 3 h
pack: docs/review/android-overlay-pet
Owns: `README.md`, `README.vi.md`
Creates: `android/ci/device-smoke.sh`, `plans/android-overlay-pet/progress/5-device.md`
AX: AX-01 device-smoke prints one PASS or FAIL line per check and exits 1 on any FAIL
Accept: `bash android/ci/device-smoke.sh`

## Goal

Merge the `ffi` and `app` branches into one integration branch (rebased on the then-current `origin/main`, which may
carry native-linux-renderer changes to `rust/cat-engine`), run it on the emulator and on one GenPlay phone, fix what
breaks by re-briefing the owning lane, and open PR 1 to `main` of `GOG1071/cat-cursor-linux-focus` (no `staging`
branch there, checked 2026-12-31).

## device-smoke.sh (each check goes red if its feature is broken; numbers are PACK acceptance lines)

1. Install the debug APK; `appops set com.catcursorpet.app SYSTEM_ALERT_WINDOW deny`; launch; `uiautomator dump` holds
   the PACK step 2 card title and "Start cats" is disabled (acc. 1). `cmd appops ... allow`, `pm grant ... POST_NOTIFICATIONS`.
2. Relaunch with `autostart=1`: `dumpsys activity services com.catcursorpet.app` shows the service in the foreground
   with type `specialUse`; `catpet: windows n=` >= 2; `dumpsys window windows` lists no window of the package larger
   than half the screen (touch pass-through, acc. 3, 4); `dumpsys notification --noredact` shows the three actions (acc. 3).
3. Screenshot (`screencap -p`) inside the cat window's frame: non-transparent cat pixels present (acc. 3).
4. `input tap` on the cat (position from the `catpet: probe` line): `catpet: touch` line and the probe `state` changes
   within 2 s (acc. 5); `input swipe` from the yarn: the probe yarn position follows the swipe end (acc. 6).
5. Play action (`am broadcast` of the notification's Play intent): `catpet: mode play=1`, a full-screen window present;
   after `playIdleMs` + 1 s: `play=0` and the window gone (acc. 7). Hide / Show / Stop actions: window count 0 / back /
   service gone (acc. 8).
6. `input keyevent 223` (screen off): `catpet: frame n=` stops increasing; `224` + unlock: it resumes (acc. 9).
7. Rotation (`settings put system user_rotation 1`): a `catpet: resize` line with swapped width and height, every probe
   position inside the new bounds within 2 s (acc. 10).
8. CPU: `top -b -n 5 -d 2 -p <pid>` mean CPU for one roaming cat, written to `progress/5-device.md` with PASS/FAIL against
   `frameBudgetMs` (acc. 13).

Not covered by the script, checked by the fresh `t1k-tester` against the pack line by line with a capture each:
acc. 2 (system settings page), 11 (each setting live), 12 (sound by ear on the GenPlay phone stream and `dumpsys audio`
player state), window jitter (a `screenrecord` of a roaming cat; jitter -> raise `windowMarginDp` in `tuning.json`
first, then report). `ADB` env as in phase 1 for the GenPlay run; release the lease the same session.

README.md and README.vi.md: an "Android" section (install the APK, the two permissions, play mode, what Android does
not allow).
