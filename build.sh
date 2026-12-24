#!/bin/sh
# Builds mali-tile-bug.apk (arm64) with the NDK and the SDK's build tools; no Gradle.
# Needs: Rust with the aarch64-linux-android target, ANDROID_HOME (the SDK, with build-tools,
# a platform and the NDK), and Java for apksigner. On Windows, run it from Git Bash.
set -e
cd "$(dirname "$0")"

: "${ANDROID_HOME:?set ANDROID_HOME to the Android SDK}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -1)}"
TOOLS="$(ls -d "$ANDROID_HOME"/build-tools/* | sort -V | tail -1)"
PLATFORM="$(ls -d "$ANDROID_HOME"/platforms/android-* | sort -V | tail -1)"
case "$(uname -s)" in
    Linux*) HOST=linux-x86_64; CLANG=aarch64-linux-android26-clang; EXE= ;;
    Darwin*) HOST=darwin-x86_64; CLANG=aarch64-linux-android26-clang; EXE= ;;
    *) HOST=windows-x86_64; CLANG=aarch64-linux-android26-clang.cmd; EXE=.exe ;;
esac
LLVM="$NDK/toolchains/llvm/prebuilt/$HOST/bin"

# 16 KB pages, which Android 15 and later devices may use.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$LLVM/$CLANG"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --release --target aarch64-linux-android

OUT=target/apk
rm -rf "$OUT"
mkdir -p "$OUT/lib/arm64-v8a"
cp target/aarch64-linux-android/release/libmain.so "$OUT/lib/arm64-v8a/"
"$TOOLS/aapt2$EXE" link -o "$OUT/unaligned.apk" --manifest android/AndroidManifest.xml -I "$PLATFORM/android.jar"
(cd "$OUT" && "$TOOLS/aapt$EXE" add unaligned.apk lib/arm64-v8a/libmain.so > /dev/null)
"$TOOLS/zipalign$EXE" -P 16 -f 4 "$OUT/unaligned.apk" "$OUT/aligned.apk"

# The debug keystore Android Studio and the SDK make; created here if missing.
KEYSTORE="${KEYSTORE:-$HOME/.android/debug.keystore}"
if [ ! -f "$KEYSTORE" ]; then
    mkdir -p "$(dirname "$KEYSTORE")"
    keytool -genkeypair -keystore "$KEYSTORE" -storepass android -keypass android -alias androiddebugkey \
        -dname "CN=Android Debug,O=Android,C=US" -keyalg RSA -keysize 2048 -validity 10000
fi
case "$(uname -s)" in
    Linux*|Darwin*) SIGNER="$TOOLS/apksigner" ;;
    *) SIGNER="$TOOLS/apksigner.bat" ;;
esac
"$SIGNER" sign --ks "$KEYSTORE" --ks-pass pass:android --key-pass pass:android --out mali-tile-bug.apk "$OUT/aligned.apk"
echo "built $(pwd)/mali-tile-bug.apk"
