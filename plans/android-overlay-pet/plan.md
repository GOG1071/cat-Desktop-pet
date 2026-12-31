# Plan: Android floating overlay pet + signed Android release build

User request (verbatim): "add an android build pipeline too". Choice taken by the user: "Floating overlay pet": an
Android app that draws the cats over other apps, cats roam, react to taps and follow the finger, reusing the Rust cat
engine through the NDK; CI builds a signed APK and AAB on every `v*` tag in the existing release workflow.

Hardness: phases=7 new=4 modules=3 lanes=2
Flags: --auto
Repo: `GOG1071/cat-cursor-linux-focus` (git remote `fork`; releases v2.2.0 and v2.2.1 live there, checked with
`gh release list` 2026-12-31). PR base: `main` (no `staging` branch, `git ls-remote --heads fork staging` empty).
Review pack: `docs/review/android-overlay-pet/` (level big). Contract: `contract.md` (this directory).

## Forecast

Cap: 70% max while the phone render cost (phase 1) is UNMEASURED.

| Outcome (measurable) | Confidence | Basis |
|---|---|---|
| A cat roams over other apps on a real phone, reacts to a tap, chases a dragged yarn ball (phase 5 smoke all PASS) | 65% | ESTIMATED: engine API is host-agnostic (`HostCmd::Fast` takes the desktop strings, `rust/cat-engine/src/contract.rs:179-190`); risk is the per-window model (contract A4) |
| One roaming cat costs at most `frameBudgetMs` (10 ms) per frame at 30 fps on the GenPlay phone | 50% | ESTIMATED from desktop p95 2.98-3.44 ms per cat at px 1.6-2 and 10.5-10.7 ms at px 3.2 (`plans/native-linux-renderer/progress/1-render.md:21-24`, one i5-14600KF P-core per `rust/cat-engine/tests/accept-render.sh:6`), phone core assumed 1.5-2.5x slower, buffer scale capped; UNMEASURED until phase 1 |
| A `v*` tag attaches a signed APK and AAB to the GitHub release | 70% | DOCUMENTED pattern already in `.github/workflows/release.yml:50-121`; signing self-tested locally by phase 6 and on CI by phase 7 before any tag |
| Touches outside the cats reach the app below (no blocked screen) | 70% | DOCUMENTED Android 12 untrusted-touch rule avoided by small touchable windows (contract A4) |

Success rate: phase 1 80%, phases 3+4 70% (JNI + window model), phase 6 85%, phase 7 90% once secrets exist;
overall 50% (<= weakest critical dependency: phone render cost).
Effect (low/likely/high): AI time 13 / 17 / 26 h; APK size 6 / 10 / 16 MB (two ABIs, tiny-skia + cosmic-text, ESTIMATED);
battery: one cat at 30 fps 5 / 10 / 20% of one big core, ESTIMATED. May be slower/costlier: a release now waits on one
more job (android, ~15-25 min on ubuntu-24.04, ESTIMATED from cold cargo + Gradle builds).
Uncertainties (by impact): 1. phone CPU render cost -> phase 1 bench, 2 h, before phase 2. 2. window move jitter and
`updateViewLayout` IPC cost with several cats -> hysteresis (A4), measured in phase 5 (screenrecord + CPU), 0.5 h; if it
fails, larger fixed windows moved rarely (`windowMarginDp` up) before any redesign. 3. JNI name drift between Kotlin
and Rust -> one export list `android/native/jni-exports.txt` checked from both sides in phases 3 and 4, 0 extra h.
Kill / no-regression: main cat at px 1.5 above 10 ms p95 on the phone -> stop after phase 1, re-plan around the GPU spike;
any desktop job in `release.yml` changing behaviour -> revert phase 6's commit (the android job is additive).
Re-score: none yet.
Not checked: Play Console review of the `specialUse` declaration; OEM overlay quirks (Xiaomi/Huawei extra overlay
toggles); tablets and foldables; Android 17 previews; battery drain over hours; whether a build of `rust/cat-engine` for
`aarch64-linux-android` succeeds (phase 1 is the first build; fontdb loads no font there, contract A1).

## Phases

| # | Phase | Lane | AI wall-clock (h) | File |
|---|-------|------|-------------------|------|
| 1 | Measure the engine on a real phone (renderer decision) | serial | 2 | phase-1-phone-bench.md |
| 2 | Contract rev 1 + buildable Rust and Gradle skeletons | serial | 2 | phase-2-contract.md |
| 3 | Rust JNI crate `android/native` | ffi | 4 | phase-3-ffi.md |
| 4 | Kotlin app: settings, permission flow, service, overlay windows, sound | app | 6 | phase-4-app.md |
| 5 | Integration, emulator + GenPlay phone smoke, README, PR 1 | serial | 3 | phase-5-integration.md |
| 6 | Signed AAB + APK job in `release.yml`, PR 2 | serial | 2 | phase-6-ci.md |
| 7 | Upload key, repo secrets, CI dry run (human gate) | serial | 1 | phase-7-secrets.md |

Total AI wall-clock: 16 h critical path (2 + 2 + max(4, 6) + 3 + 2 + 1), below the 20 h row sum because phases 3 and 4
run in parallel; waits: one GenPlay lease in phase 1 and one in phase 5 (~0.5 h each), one CI run in phase 7 (~0.5 h),
the user's answer on the upload key (phase 7 only; phases 1-6 never wait on it).
PRs: 2

## Recommended approach (5 lines)

1. Keep the Rust engine as is; a new crate `android/native` (own Cargo workspace) wraps `World` behind JNI and feeds it
   the desktop C1 fast strings, so no engine or desktop file changes.
2. Draw each cat and each yarn ball in its own small touchable overlay window (CPU tiny-skia into the window Surface),
   because a full-screen overlay blocks the phone's touches on Android 12+.
3. "Follow the finger" = while a drag that started on a cat or yarn lasts, plus an explicit play mode; Android gives an
   app no position for touches made in other apps.
4. Measure CPU cost on a real phone first (phase 1); the GPU path is the fallback only if the CPU path misses.
5. One `android` job in `release.yml`, one shared `build-release.sh`, signing only from four repo secrets.

## Dependencies

- Critical path: 1 -> 2 -> 4 -> 5 -> 6 -> 7 (phase 3 runs beside phase 4 and is shorter).
- Blocked by: nothing for phases 1-6. Phase 7 is blocked by the user's upload-key answer (Human steps).
- Blocks: the first `v*` tag after PR 2 merges ships the Android files; this plan never pushes a tag.
- Outside this plan: the native-linux-renderer lanes (worktrees `native-p1`..`native-p3`, `gpu-spike`) keep editing
  `rust/**`; this plan reads `rust/cat-engine` and `rust/overlay-native/src/audio` and writes nothing under `rust/`.
  A `World` API change there breaks phase 3's build (risk row 3).
- Tree step: flat. The plan has 2 lanes, at or below the planner's flat limit (decline recorded with
  `t1k-tree.cjs trigger plans/android-overlay-pet --no-tree`).

## Human steps (do first)

| Step | Unblocks | Where / exact command | Why an agent cannot | Timing |
|---|---|---|---|---|
| Upload key: say yes to "the agent generates an Android upload keystore, keeps it in the studio vault and sets the 4 secrets on GOG1071/cat-cursor-linux-focus", or put your own keystore in the vault with `t1k vault request android-upload-keystore` | phase 7 | the agent runs `keytool`, `t1k vault`, `gh secret set` after the yes | credentials are the owner's own yes | later: needed only after phase 6; ask at plan approval, nothing earlier waits on it |

Secrets the user's yes creates (repo `GOG1071/cat-cursor-linux-focus`, Actions secrets; none exist today, `gh secret
list` empty 2026-12-31): `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
`ANDROID_KEY_PASSWORD`. No Play service account: this plan does not publish to Play.

## Planning waves

Group A: run
Group B: run
Review: 1 reviewer
Fan-out: 2 lanes
Facts: lanes=2 new-rows=4

Group B runs because the ledger has NEW rows. The one reviewer is the fresh agent that checks and approves the review
pack (the user asked for that check); no other review stage runs.

## Verification topology

| Lane | Verifier | Concurrent? |
|------|----------|-------------|
| ffi | `bash android/ci/test-native.sh` | yes, host cargo + one Android target build |
| app | `bash android/ci/test-app.sh` | yes, Gradle JVM tests + lint, no device |

Lane sizing: tier=sonnet UNMEASURED; lanes=2; p=0.8; P(all land)=0.64 (information, not a cap)

## Contract

Owner: plan author; a change request goes to the Owner, who re-briefs the lane
File: contract.md
Test: android/native/tests/contract_test.rs

## Decision register

| # | Decision | Taken |
|---|---|---|
| D1 | Window model | One small touchable overlay window per cat and per yarn ball (A4); no full-screen visible window outside play mode, because Android 12+ blocks touches through it above 0.8 opacity; Kotlin adds the margin |
| D2 | Renderer and its numbers | CPU tiny-skia into each window's Surface via `ANativeWindow` (RGBA_8888). Rule for phase 1: `renderScaleCap` = the largest px in {2.0, 1.5} whose p95 for the main cat plus `World::step` is at most `frameBudgetMs / 2`; `maxExtraCats` = how many more cats fit in `frameBudgetMs` at that px, at most 3. GPU (wgpu/vello) only if the kill criterion trips |
| D3 | Engine boundary | `android/native` crate, own workspace, JNI surface A2 (`jni-exports.txt`), feeds `HostCmd::Fast` with the C1 strings; nothing under `rust/` changes |
| D4 | Sound | Desktop decoder and mixer compiled by `#[path]` from `rust/overlay-native/src/audio/{decode,mix}.rs` as sibling modules, `rodio` with `symphonia-mp3` only, PCM pulled by a Kotlin `AudioTrack` (A7) |
| D5 | Delivery | Lanes push a branch and report; phase 5 opens PR 1 (app) to `main`; phase 6 opens PR 2 (CI); phase 7 adds the pin file to PR 2, which merges only after the dry run is green |
| D6 | Versioning | Tag mapping only in `build-release.sh` (A9): `MAJOR*1000000 + MINOR*1000 + PATCH`, MINOR and PATCH 0-999, pre-release tags refused |
| D7 | Tests | Lean: one host contract test (Rust), the shared export list, three JVM unit tests (gestures, settings mapping, JNI names), lint, one device smoke script, one release self-test |
| D8 | applicationId | `com.catcursorpet.app` (A1) |
| D9 | Wording | All user-visible words come from `docs/review/android-overlay-pet/PACK.md`; lanes never invent one |

Straggler: integrate a lane that lands within about 2x the other lane's time; a later lane is re-briefed on the
remaining diff, never waited on in silence.

## Reuse Ledger

| # | Capability | Verdict | Evidence |
|---|---|---|---|
| 1 | Cat behaviour, roam/follow, yarn, reactions | REUSE | `World` @ `rust/cat-engine/src/world.rs:40-143` |
| 2 | Input protocol (cursor, press, release, bounds, config) | REUSE | `HostCmd::Fast` @ `rust/cat-engine/src/contract.rs:179-190`, grammar `plans/native-linux-renderer/contract.md:16-28` |
| 3 | Drawing a cat / yarn into a pixel buffer | REUSE | `draw_item` @ `rust/cat-engine/src/render/mod.rs:41` |
| 4 | Sound mixing of the original MP3s (loops, fades, one-shots) | REUSE | `Mixer` @ `rust/overlay-native/src/audio/mix.rs:42-138`, `Sounds` @ `rust/overlay-native/src/audio/decode.rs:45-64` |
| 5 | Phone render benchmark | EXTEND | method of `rust/cat-engine/benches/render_bench.rs`, plus an embedded manifest and phone px cases (the desktop bench reads a compile-time host path, `render_bench.rs:23`) |
| 6 | Cargo through mise in scripts | REUSE | `cargo_` wrapper @ `rust/cat-engine/tests/accept-render.sh:12` |
| 7 | Release artifact upload and release creation | EXTEND | `.github/workflows/release.yml:50-121` jobs + `release` job `needs` (`:111`), one more job |
| 8 | applicationId availability check | REUSE | `check-package-id.cjs` (skill `t1k-android-package-id`), run 2026-12-31 |
| 9 | Real-phone test runs | REUSE | `genplay-fleet` MCP + `gphone adb <lease> <name> --` |
| 10 | Android overlay host (Service, overlay windows, permission flow) | NEW | Kotlin; nothing in the repo or the studio-knowledge entries covers it |
| | | | reuse-search: unverified-project-not-indexed |
| | | | scope: rust/ docs/ plans/ .github/ packaging/ tools/ README.md, studio-knowledge (6 queries) \| swept: 2026-12-31 |
| 11 | Rust JNI bridge for Android | NEW | no `target_os = "android"`, no cdylib in the repo |
| | | | reuse-search: unverified-project-not-indexed |
| | | | scope: rust/ docs/ plans/ .github/ packaging/ tools/ README.md, studio-knowledge (6 queries) \| swept: 2026-12-31 |
| 12 | Gradle + cargo-ndk build of the app | NEW | no Gradle files tracked (`git ls-files` 0 matches) |
| | | | reuse-search: unverified-project-not-indexed |
| | | | scope: rust/ docs/ plans/ .github/ packaging/ tools/ README.md, studio-knowledge (6 queries) \| swept: 2026-12-31 |
| 13 | Android signing and versionCode in CI | NEW | `release.yml` references no secret except `github.token` (`:118`) |
| | | | reuse-search: unverified-project-not-indexed |
| | | | scope: rust/ docs/ plans/ .github/ packaging/ tools/ README.md, studio-knowledge (6 queries) \| swept: 2026-12-31 |

reuse-verdict: REUSE — World — scope: rust/cat-engine/src
reuse-verdict: REUSE — HostCmd::Fast — scope: rust/cat-engine/src/contract.rs, plans/native-linux-renderer/contract.md
reuse-verdict: REUSE — draw_item — scope: rust/cat-engine/src/render
reuse-verdict: REUSE — Mixer — scope: rust/overlay-native/src/audio
reuse-verdict: EXTEND — render_bench — scope: rust/cat-engine/benches
reuse-verdict: REUSE — cargo_ — scope: rust/cat-engine/tests
reuse-verdict: EXTEND — release.yml — scope: .github/workflows
reuse-verdict: REUSE — check-package-id.cjs — scope: ~/.claude/skills/t1k-android-package-id
reuse-verdict: REUSE — gphone — scope: genplay-fleet MCP, ~/.claude/skills/t1k-genplay-fleet
reuse-verdict: NEW — android overlay host — scope: repo, studio-knowledge
reuse-verdict: NEW — rust jni bridge — scope: repo, studio-knowledge
reuse-verdict: NEW — gradle cargo-ndk build — scope: repo, studio-knowledge
reuse-verdict: NEW — android release signing — scope: repo, studio-knowledge

Search behind rows 10-13: the knowledge-retrieval MCP was not connected in this session, so the studio corpus was not
swept and the project's index state is unknown (hence `unverified`, never `greenfield`). What ran: studio-knowledge
`search_knowledge`, 6 queries (android overlay floating window service; rust android NDK cargo-ndk JNI; android
signed release APK AAB github actions keystore; android applicationId package id; android obfuscation build protection;
genplay cloud phone gphone adb), zero entries covering an overlay, NDK/JNI or Android signing; local grep of the listed
paths (excl. node_modules, target, .git) for `android|ndk|jni|keystore|versionCode|applicationId|gphone|genplay|cargo-ndk|aab|apk`,
only false positives. Re-run the corpus sweep for rows 10-13 when the MCP is back, before phase 2.

Not reused, on purpose: `rust/overlay-native/src/audio/mod.rs` (its rodio output has no Android audio attributes, D4);
the build-protection notice and obfuscation baseline (`t1k-android-aab-obfuscation`) do not apply: the repo is MIT
licensed (`LICENSE:1`) and is not a studio game; R8 shrinking stays on for size.

## Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Phone CPU cost of tiny-skia too high (battery, jank) | medium | high | Phase 1 measures before any app code; buffer scale cap and extra-cat limit come from the numbers (D2); kill criterion switches to the GPU path |
| Window jitter or IPC cost when moving overlay windows | medium | medium | Hysteresis margin (A4, `windowMarginDp` in `tuning.json`), screenrecord and CPU check in phase 5; first fallback is a larger margin |
| native-linux-renderer lanes change the `World` / `draw_item` API mid-way | medium | medium | Phase 5 rebases the integration branch onto `origin/main` and rebuilds before PR 1; the break shows as a compile error in `test-native.sh` |
| Play rejects the `specialUse` foreground service | low | medium | Not in scope (no Play upload); the subtype text is in the manifest; the sideload APK works regardless |
| Users expect cats to follow the finger everywhere | high | medium | Pack states it (Not included); play mode gives full-screen following on demand |
| Android 15 refuses the foreground service start | low | high | Service started only from the visible Activity after the first overlay window is shown (A5); smoke check 2 in phase 5 |
| An Android build failure blocks the desktop release | low | high | `verify-release-build.sh` (phase 6) and the CI dry run (phase 7) before PR 2 merges; rollback = remove `android` from `needs` |
| Keystore loss or leak | low | high | Keystore only in the studio vault and Actions secrets; public fingerprint pinned in `upload-cert.sha256`, checked by every release build |
| A pre-release tag (`v2.3.0-rc1`) fails the whole release | low | medium | Deferred decision 14; no such tag exists today (`git tag`); the error names the tag |
| Sideload APK and Play build carry different signatures once Play App Signing re-signs | medium | low | Deferred decision 5; recorded for the Play enrolment step |

## Self-improvement loop

- **Signal:** `android/ci/device-smoke.sh` and `verify-release-build.sh` FAIL lines; a release run whose `android`
  job is red
- **Loop:** the repo's existing release workflow run on each `v*` tag and `workflow_dispatch` (GitHub Actions)
- **Fix:** `contract.md` / `tuning.json` for behaviour numbers, `build-release.sh` for the pipeline, a gotcha in
  `t1k-genplay-fleet` via `/t1k:sync-back` when a cloud-phone step misbehaves
- **Guard:** `verify-release-build.sh` (wrong-cert, missing-secret and bad-tag cases), the contract test and the
  shared JNI export list

## Deferred decisions

| # | Question | Options | Choice taken | Why | How to reverse |
|---|----------|---------|--------------|-----|----------------|
| 1 | Renderer on Android | CPU tiny-skia / Android Canvas (second renderer) / wgpu+vello | CPU tiny-skia, phase 1 sets the cap; GPU on kill | One renderer (no duplicate of `render/`); the GPU spike now has a desktop result (`plans/native-linux-renderer/spike-gpu.md` on branch `spike/gpu-vello`, read 2026-12-31): vello 48.9% of one core for 8 cats at 4K vs WebKit 80.6%, scene build 0.82 ms/cat on the CPU, GPU frame about 0.6 ms; it is a desktop NVIDIA/Vulkan number and says nothing about a phone GPU, so the rule stays CPU tiny-skia unless phase 1's kill criterion trips (it did not, `progress/1-bench.md`) | Change D2 (the spike result is in; the 0.82 ms/cat CPU geometry is shared by both paths, so a GPU path would not remove the fixed cost the phone bench shows) |
| 2 | Window model | small window per cat / full-screen window at 0.8 alpha | small window per cat | Full-opacity cats and working touches below | Edit A4 and D1 |
| 3 | Finger following outside our windows | play mode / accessibility service / none | drag-started following + play mode | The platform gives no position for other apps' touches; an accessibility service draws Play policy scrutiny | Edit A3/A4 |
| 4 | applicationId | `com.catcursorpet.app` / `io.github.gog1071.catcursorpet` | `com.catcursorpet.app` | Named after the app, no person or studio name; both `no-public-listing` | Edit A1 before the first Play upload (fixed after that) |
| 5 | Play App Signing key | let Play generate the app signing key / upload our own key as the app signing key | upload our own key at Play enrolment, so the sideload APK and Play installs match | Users can move between APK and Play without reinstalling | Choose the other option in Play Console at enrolment |
| 6 | ABIs | arm64-v8a only / + x86_64 / + armeabi-v7a | arm64-v8a + x86_64 | The local AVD is x86_64 (`config.ini` `abi.type=x86_64`); 32-bit phones are rare at API 26+ | Edit A1 and the cargoNdk task |
| 7 | minSdk | 26 / 29 / 31 | 26 | First level with `TYPE_APPLICATION_OVERLAY` | Edit A1 |
| 8 | Android defaults | desktop defaults / phone defaults | `scale 0.5`, `mode roam`, `maxFps 30`, provisional | Desktop scale 0.85 makes a cat about half a phone's width (CAT_BOX 260 px wide, `contract.rs:24`) | Edit A6 and `tuning.json` |
| 9 | Android job in the release `needs` | required / optional | required | No release silently missing the Android files; failures are loud | Remove `android` from `needs` in `release.yml` |
| 10 | Dev tools on this machine | install / skip | phase 1 installs `cargo-ndk` and the two Rust Android targets for rust 1.100.1 in user scope | Needed to build; nothing system-wide | `cargo uninstall cargo-ndk`; `rustup +1.100.1 target remove aarch64-linux-android x86_64-linux-android` |
| 11 | GenPlay use | phase 1 + phase 5 / emulator only | one phone lease in phase 1 and one in phase 5, released the same session | Real-phone numbers decide the renderer; the user named GenPlay for this | Run phases on the emulator only and mark the phone rows "not tested" |
| 12 | Settings UI toolkit | androidx.preference / Jetpack Compose | androidx.preference | A settings list is what it is built for; fewer dependencies | Replace the settings screen in phase 4 |
| 13 | Upload-key path offered first | agent generates / user provides | agent generates after the user's yes (Human steps), stored in the studio vault | One click for the user; the yes itself stays the user's | User provides via `t1k vault request android-upload-keystore` |
| 14 | Pre-release tags (`v2.3.0-rc1`) | refuse / map to a lower versionCode | refuse with a message | No silent version guess; no such tag exists today | Extend the mapping in `build-release.sh` and A9 |
| 15 | Restart after Android kills the app | `START_NOT_STICKY` / `START_STICKY` | `START_NOT_STICKY` | A background restart needs a visible overlay first on Android 15; a sticky restart could fail in the background | Change A5 and add a restart path that shows a window first |
