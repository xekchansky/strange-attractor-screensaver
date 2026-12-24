# Android live wallpaper

The Android shell is a `WallpaperService` in Kotlin over the shared Rust
player. The wallpaper gets an `android.view.Surface` from the system; JNI hands
`ANativeWindow_fromSurface` to `attractor-gpu`, which creates the same wgpu swap
chain the desktop shells use (ADR-2 in the design document). There is no second
renderer and no raw EGL code in this shell.

| Path | Contents |
| --- | --- |
| `app/src/main/kotlin/…/AttractorWallpaperService.kt` | Engine lifecycle, one rendering thread per visible surface, 60 Hz loop |
| `app/src/main/kotlin/…/NativeBridge.kt` | The six JNI entry points |
| `app/src/main/kotlin/…/SettingsActivity.kt` | Pin, random pool, colour mode and overlay picker; also the system's live-wallpaper settings screen |
| `app/src/main/kotlin/…/SettingsModel.kt` | The picker rules and the storage mapping, pure Kotlin with JVM tests |
| `app/src/main/kotlin/…/Preferences.kt` | The four settings values in `SharedPreferences` |
| `build-native.sh` | `cargo ndk` build of `attractor-ffi` into `app/src/main/jniLibs/` |

The JNI names are spelled out in `rust/crates/attractor-ffi/src/android.rs`;
`cargo test -p attractor-ffi` compares the two sides and fails on a typo, which
would otherwise surface only as an `UnsatisfiedLinkError` on a device. It also
pins the widened `create` contract: besides the surface, size and seed,
`create` carries the pin, the random pool as a string array, the colour-mode
name and the overlay flag. `settings_from_fields` maps them into the shared
`Settings`; an unknown mode name is logged and ignored, so it drops only the
mode and keeps the other choices.

## Build

Prerequisites: JDK 17, Android SDK with `platforms;android-35` and
`build-tools;35.0.0`, the NDK, `cargo-ndk`, and the Rust targets
`aarch64-linux-android` and `x86_64-linux-android`.

```bash
rustup target add aarch64-linux-android x86_64-linux-android
cargo install --locked cargo-ndk
export ANDROID_NDK_HOME=/path/to/ndk

./build-native.sh                 # arm64-v8a and x86_64
./gradlew assembleDebug lint
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

`./build-native.sh arm64-v8a` builds one ABI; the emulator needs `x86_64`.
Without a built library the APK still assembles but the wallpaper fails at
`System.loadLibrary`; CI always builds the libraries first.

The published APK is signed with the debug key: release signing needs a
keystore that cannot live in the repository. Play/F-Droid packaging remains a
release-time follow-up (design I12).

## Settings

The picker offers the validated catalog (the same list the player draws from)
plus "Random each time", the random pool as a checklist with Select all /
Clear all, the colour mode and the formula-overlay switch. The values live in
the `settings` preferences file under the keys and meanings the desktop
`settings.json` uses:

| Key | Type | Absent means |
| --- | --- | --- |
| `attractor` | `String` | random each time |
| `attractors` | `StringSet` | the whole catalog |
| `color_mode` | `String` | the mode sampled with the selection |
| `show_overlay` | `Boolean` | `true` |

A blank pin or mode is stored as an absent key. A pool that names no current
attractor behaves as the whole catalog, and an unknown pinned id falls back to
a random attractor, so a removed attractor never breaks the wallpaper. A
wrong-typed or unknown stored value degrades only its own field — the picker
and the rendering thread never crash on a hand-edited preferences file. When
the catalog cannot be listed, the screen says so and Save is unavailable, so
the stored model is never silently reset.

The system wallpaper picker opens the activity through
`android:settingsActivity` in `res/xml/wallpaper.xml`; the launcher icon opens
the same screen with a "Set as wallpaper" button. A change applies the next
time the wallpaper engine starts (re-apply the wallpaper or lock/unlock).

`./gradlew testDebugUnitTest` runs the picker rules on the JVM; `lint` runs as
part of the CI `android` job together with the APK build.

## Manual checklist

Run once on the emulator and once on the friend's phone at the milestone:

1. Install, open the app, pick a named attractor, "Set as wallpaper": the
   attractor animates and shows its formula overlay.
2. Pick "Random each time", re-apply: a different attractor appears.
3. Clear all pool boxes but two, save, re-apply several times: only those two
   attractors appear.
4. Pin an attractor outside the pool, save, re-apply: the pinned attractor
   runs anyway.
5. Choose the Age colour mode: the trail is grayscale; "Attractor default"
   varies with the selection.
6. Turn the overlay off, save, re-apply: the corner text is gone.
7. Change the attractor to a stale id in `SharedPreferences` (or reinstall a
   build without it): the wallpaper still starts with a random attractor.
8. Write a wrong-typed value into a preference (`adb shell run-as
   com.xekchansky.strangeattractor` or a debug build): the picker opens and
   that field alone falls back to its default, without a crash.
9. Rotate the device: the picture keeps running and fills the new surface.
10. Home, open another app, return: rendering stops while invisible and
    resumes without recreating a broken surface.
11. Lock and unlock: the wallpaper restarts cleanly.
12. `adb logcat -s AttractorWallpaper`: no repeating errors during a few
    minutes of rendering.
