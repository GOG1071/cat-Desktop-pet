# Phase 7: Upload key, repository secrets and a CI dry run (serial, human gate)

Lane: serial
Depends-on: 6
Gate: human
Status: BLOCKED
AI wall-clock: 1 h
pack: none (credentials and CI; nothing a user sees)
Creates: `android/ci/upload-cert.sha256`, `android/ci/verify-ci-artifact.sh`
AX: AX-01 verify-ci-artifact.sh takes an optional run id (default: the newest release.yml run on the branch) and prints PASS or the failing check
Accept: `bash android/ci/verify-ci-artifact.sh`

## Goal

Real signing on GitHub. BLOCKED until the user answers the "Upload key" human step in `plan.md`: credentials are
never decided by an agent.

## Steps (after the yes)

1. Default path (user lets the agent make the key): `keytool -genkeypair` (RSA 4096, validity 25 years, alias
   `catpet-upload`) in a temp dir, store the keystore and both passwords in the studio vault (`t1k vault`), delete the
   temp copy; never in the repo or chat. Other path: the user puts an existing keystore in the vault with
   `t1k vault request android-upload-keystore`.
2. `gh secret set` on `GOG1071/cat-cursor-linux-focus`: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`,
   `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` (values piped from the vault, never printed).
3. Commit the public fingerprint to `android/ci/upload-cert.sha256` on PR 2's branch.
4. `gh workflow run release.yml --ref <PR 2 branch>` (the `release` job is skipped off tags, `release.yml:110`; the
   other build jobs also run, the macOS one may queue or fail without effect); `verify-ci-artifact.sh` downloads the
   run's android artifact and checks the APK and AAB certificates against `upload-cert.sha256` and versionCode 1 /
   versionName `0.0.0-dev`. Green -> PR 2 may merge. The next `v*` tag the user pushes then ships the Android files with
   the desktop ones; this plan never pushes a tag.
