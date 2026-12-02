# Installing Metocast on Android

The Android app (`src-tauri/gen/android`, application ID `com.metocast.app`, Android 7.0 or later)
is a client of a Metocast server on the same network: it does not run a server or a database of
its own. It connects by the server's address and token, like the other clients.

## Install from a release

1. On the phone or tablet, open the latest
   [release](https://github.com/church-helpers-hungary/metocast/releases/latest) and download
   `app-universal-release.apk`.
2. Open the downloaded file. Android asks to allow installs from the browser (or Files app) the
   first time: allow it, go back and tap **Install**.
3. Open Metocast and connect it to the server's address and token (the Mac's Settings shows both).

The Android app ships the Sanctum interface only: the classic interface is a desktop layout, so
the `build-android` job builds with `METOCAST_UI=sanctum` and Settings has no interface chooser.

A newer release installs over the old one and keeps its settings, because every release is signed
with the same key.

The app talks to the server over plain `http://` and `ws://` on the local network, so its release
builds allow unencrypted traffic (`usesCleartextTraffic` in `src-tauri/gen/android/app/build.gradle.kts`).

## How releases are built and signed

The `build-android` job in `.github/workflows/build.yml` builds the app on every push to `master`
and on each `v*` tag, and the tag's release attaches the `.apk` (to install directly) and the
`.aab` (the format Google Play takes). Its version is the tag's, through `src-tauri/tauri.conf.json`.

The job signs with four repository secrets, which `build.gradle.kts` reads from the environment:

| Secret                      | What it holds                                                    |
| --------------------------- | ---------------------------------------------------------------- |
| `ANDROID_KEYSTORE`          | the release keystore (`.jks`), base64-encoded                    |
| `ANDROID_KEYSTORE_PASSWORD` | the keystore's password                                          |
| `ANDROID_KEY_ALIAS`         | the key's alias in the keystore                                  |
| `ANDROID_KEY_PASSWORD`      | the key's password (the keystore's, unless it was given its own) |

Without `ANDROID_KEYSTORE` the job builds a debug APK instead, which cannot update a release
install. **Keep the keystore and its password backed up outside this Mac.** Android only installs
an update signed with the same key, so if the key is lost, every phone has to uninstall the app and
install it again.

To make the keystore and the secrets once:

```bash
mkdir -p ~/.android-keys && keytool -genkey -v -keystore ~/.android-keys/metocast-release.jks -alias metocast -keyalg RSA -keysize 2048 -validity 10000
test -s ~/.android-keys/metocast-release.jks && base64 -i ~/.android-keys/metocast-release.jks | gh secret set ANDROID_KEYSTORE
gh secret set ANDROID_KEY_ALIAS --body metocast
gh secret set ANDROID_KEYSTORE_PASSWORD
gh secret set ANDROID_KEY_PASSWORD
```

## Building locally

You need JDK 17, the Android SDK (platform 36, build-tools 36.0.0) with NDK 27.0.12077973, and the
Rust targets `aarch64-linux-android`, `armv7-linux-androideabi`, `i686-linux-android` and
`x86_64-linux-android`. Then:

```bash
export ANDROID_HOME=<the SDK folder> NDK_HOME=$ANDROID_HOME/ndk/27.0.12077973
pnpm tauri android build --apk --debug
```

For a signed release build, also set `ANDROID_KEYSTORE_PATH` (the `.jks` file),
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`, and leave out
`--debug`. The files land under `src-tauri/gen/android/app/build/outputs/`.

## Google Play

Google Play takes the signed `.aab` from the release. Publishing there needs a Play Console
developer account, a store listing with the [privacy policy](../privacy.md), and the content
rating and data safety forms. A new personal developer account must first run a closed test with
at least 12 testers for 14 days before it can publish to production. The upload is not automated.
