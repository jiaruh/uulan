#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ANDROID_DIR="$ROOT_DIR/mobile/android"
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"

if [[ ! -d "$ANDROID_HOME" ]]; then
    echo "错误：未找到 Android SDK：$ANDROID_HOME" >&2
    exit 1
fi

printf 'sdk.dir=%s\n' "$ANDROID_HOME" > "$ANDROID_DIR/local.properties"

if [[ -x "$ROOT_DIR/tools/build-android-ffi.sh" ]]; then
    echo "==> 构建 Rust mobile-ffi (.so)..."
    "$ROOT_DIR/tools/build-android-ffi.sh"
fi

echo "==> 执行 Android 单元测试与 Debug APK 构建..."
cd "$ANDROID_DIR"
./gradlew :app:testDebugUnitTest :app:assembleDebug

APK_PATH="$ANDROID_DIR/app/build/outputs/apk/debug/app-debug.apk"
if [[ -f "$APK_PATH" ]]; then
    echo "==> APK 构建完成: $APK_PATH"
    unzip -l "$APK_PATH" | grep -E "lib/.*/libuulan_mobile\.so" || true
fi
