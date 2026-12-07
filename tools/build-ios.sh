#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
IOS_DIR="$ROOT/mobile/ios"
XCODEGEN_BIN="${XCODEGEN_BIN:-$(command -v xcodegen || true)}"

if [[ "${1:-}" != "--skip-ffi" ]]; then
  "$ROOT/tools/build-ios-ffi.sh"
fi

if [[ -z "$XCODEGEN_BIN" || ! -x "$XCODEGEN_BIN" ]]; then
  echo "error: xcodegen not found (brew install xcodegen, or set XCODEGEN_BIN)" >&2
  exit 1
fi

cd "$IOS_DIR"
"$XCODEGEN_BIN" generate --spec project.yml

xcodebuild \
  -project "$IOS_DIR/UulanIOS.xcodeproj" \
  -scheme UulanIOS \
  -configuration "${CONFIGURATION:-Debug}" \
  -sdk iphonesimulator \
  -destination "generic/platform=iOS Simulator" \
  CODE_SIGNING_ALLOWED=NO \
  build
