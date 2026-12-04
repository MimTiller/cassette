# Building and testing the Android app

How to build `discord-clone` for a phone and test it on the emulator, on this
host setup. Written for someone who has never seen it.

## The pieces

- **App:** `discord-clone/` — Rust, idealyst `ui!` macro. The Android wrapper
  project is *generated* by `idealyst build --android` under
  `discord-clone/target/idealyst/discord-clone/android/wrapper/` (a Kotlin
  Gradle project with the Rust library spliced in).
- **Toolchain:** the idealyst CLI at
  `/root/opt/idealyst-cli-2.5.1/bin/idealyst`, the Android SDK at
  `/root/android-sdk` (platform-tools, build-tools 36.0.0, NDK
  `30.0.16248370`), Kotlin at `/root/kotlinc`.
- **Emulator:** an **x86_64** Android emulator running in the Docker container
  `rwnd-emu` on host `.17` (reachable as `ssh h17`). The build host is a
  different machine (`.50` in the script comments), so the x86_64 library is
  built here and spliced into the arm64 phone APK.

## Prerequisites

Source the environment file before any build or emulator step:

```sh
. /root/android-env.sh
```

It sets `ANDROID_HOME`/`ANDROID_SDK_ROOT` (`/root/android-sdk`),
`ANDROID_NDK_HOME` (NDK 30), `PATH` entries for platform-tools, build-tools 36
and kotlinc, and the `CC_`/`CXX_`/`AR_aarch64_linux_android` variables so C/C++
code inside crates (aws-lc for QUIC, tract for the noise model) compiles with
the NDK clang for API 26+. There are no secrets in it.

The release APK is signed with the debug keystore at
`/root/.android/debug.keystore` (password `android`) — nothing to configure.

## Build for a phone

From the repo root, with the environment sourced:

```sh
/root/opt/idealyst-cli-2.5.1/bin/idealyst build --android --release
```

This generates the Android wrapper project, cross-compiles the Rust library for
`aarch64-linux-android`, builds the APK with Gradle, and writes
`discord-clone/dist/android/discord-clone-0.0.1.apk` (signed with the debug
keystore). Install it on a phone with `adb install -r` or just copy it over.

App metadata (bundle id `ai.truday.idealyst.discord_clone`, version, name) comes
from `[package.metadata.idealyst.app]` in `discord-clone/Cargo.toml`.

## Test on the emulator

The emulator is x86_64 inside Docker on `.17`; the phone APK is arm64. So the
workflow is: build the app's **x86_64** library, splice it into a copy of the
phone APK (which supplies the dex and resources), re-align, re-sign with the
debug key, and install/launch that in the container. Scripts on the build host:

- `/root/emu-cycle.sh` — one full cycle: builds the x86_64 wrapper library
  (`cargo build --release --target x86_64-linux-android`, with its own
  `CC_x86_64_linux_android`/linker overrides and `RUSTFLAGS="--cfg=web_sys_unstable_apis"`),
  then `/root/emu-apk.sh`, then `scp` to `.17`, `docker cp` into `rwnd-emu`,
  `adb install -r`, force-stop and relaunch via `monkey`. On success: `cycle done`.
- `/root/emu-apk.sh` — the splice alone: strips the x86_64
  `libdiscord_clone_android_wrapper.so`, removes `META-INF/*` (old signature),
  zips the `.so` into `lib/x86_64/` next to the arm64 one, `zipalign`s, and
  `apksigner sign`s with the debug keystore. Output:
  `/root/emu-apk/rwnd-emu.apk`.
- `/root/emu-shot.sh <name>` — screenshot via `adb exec-out screencap`, saved
  as `/root/emu-<name>.png`.
- `/root/emu.sh tap X Y | text STRING | back | swipe X1 Y1 X2 Y2 | key CODE` —
  drive the emulator with `adb shell input` (pixel coordinates).
- `/root/emu-tree.sh` — dump the visible UI hierarchy
  (`uiautomator dump`) and list every node that carries text, with its bounds.

Typical loop:

```sh
. /root/android-env.sh
/root/emu-cycle.sh
/root/emu-shot.sh after-login
/root/emu-tree.sh
/root/emu.sh tap 540 1200
```

## Known gotchas

- **The `[patch]` lives in `.cargo/config.toml` at the repo root, not in
  `discord-clone/Cargo.toml`.** It pins the media-stream family
  (`media-stream`, `web-glue`, `runtime-tls`) to one git revision so the app
  and the idea-chat call crates unify into a single copy. It must be in
  `.cargo/config.toml` because the generated Android wrapper project (under
  `target/`, which sits below the repo root) does **not** inherit this
  manifest's `[patch]` — a `[patch]` in `discord-clone/Cargo.toml` would only
  apply to the app crate, and the build would fail with two copies of the
  media-stream family.
- **The emulator scripts hardcode `/root/cassette-ic`** (a different checkout)
  for the APK and wrapper target paths. When running from another worktree,
  either run the phone build there first, or adjust those paths in
  `emu-apk.sh` / `emu-cycle.sh`.
- **The phone APK is arm64; the emulator is x86_64.** Installing the phone APK
  directly on the emulator does not run (no matching native library). Always go
  through `emu-cycle.sh`, which splices in the x86_64 `.so` built separately.
- **System-bar tint over JNI:** `discord-clone/src/android_ui.rs` calls
  `setStatusBarColor`/`setNavigationBarColor` and clears the light-icon system
  UI flags at startup, because the generated Android project uses a light
  system theme and the app is dark. It runs on the JNI crates
  (`jni`, `ndk-context`), which are Android-only dependencies in
  `Cargo.toml` under `[target.'cfg(target_os = "android")'.dependencies]`.
  The colour is a fixed constant, not the theme: it runs before the theme is
  installed (reading the theme then panics the mount). If you see a white bar
  above the app, that code did not run.
- **`idealyst dev` defaults to web only** (`targets = ["web"]` in
  `[package.metadata.idealyst.app]`); Android is an explicit
  `--android`/`run android` invocation, not part of the default fan-out.
