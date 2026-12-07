#!/bin/zsh
# Builds the Mac app and packages it as dist/uulan.app (signed), plus the bare binary
# dist/uulan for running from Terminal.
#   tools/package-mac.sh              build (release), package, sign
#   tools/package-mac.sh --no-build   package what target/release already has
#
# $UULAN_BUNDLE_ID overrides the bundle id (io.github.jizizr.uulan): macOS ties the Screen Recording /
# Accessibility grants to it, so a build that should keep an earlier build's grants needs that id.
#
# Signing: $UULAN_SIGN_ID (identity name or SHA-1) if set, else the first "Apple Development"
# or "Developer ID Application" identity in the keychain, else ad-hoc. macOS keeps the Screen
# Recording / Accessibility grants across updates only for a real identity: an ad-hoc signature
# changes with every build, and the app has to be allowed again after each one.
set -eu
ROOT=${0:A:h:h}
DIST=$ROOT/dist
BIN=$ROOT/target/release/uulan
APP=$DIST/uulan.app
cd $ROOT

if [[ ${1:-} != --no-build ]]; then
  cargo build --release -p uulan
fi
[[ -x $BIN ]] || { echo "no $BIN: build first"; exit 1; }

version=$(sed -n 's/^version = "\(.*\)"/\1/p' client/Cargo.toml | head -1)
build=$(date +%Y%m%d%H%M)

tmp=$DIST/.uulan.app.tmp
rm -rf $tmp
mkdir -p $tmp/Contents/MacOS $tmp/Contents/Resources
cp $BIN $tmp/Contents/MacOS/uulan
cp client/macos/AppIcon.icns $tmp/Contents/Resources/
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$build/" client/macos/Info.plist > $tmp/Contents/Info.plist
printf 'APPL????' > $tmp/Contents/PkgInfo
if [[ -n ${UULAN_BUNDLE_ID:-} ]]; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleIdentifier $UULAN_BUNDLE_ID" $tmp/Contents/Info.plist
fi

id=${UULAN_SIGN_ID:-}
if [[ -z $id ]]; then
  id=$(security find-identity -v -p codesigning | awk '/"(Apple Development|Developer ID Application):/ {print $2; exit}')
fi
if [[ -n $id ]]; then
  codesign --force --sign "$id" --timestamp=none $tmp
  how="signed ($(codesign -dvv $tmp 2>&1 | sed -n 's/^Authority=\([^:]*\):.*/\1/p' | head -1))"
else
  codesign --force --sign - $tmp
  how="ad-hoc signed: Screen Recording / Accessibility must be allowed again after each update"
fi
codesign --verify --strict $tmp

# Swap in. For a running app macOS checks Screen Recording against its executable, which must
# still exist, and the bundle at the path it was launched from, which must carry the same
# signature identity. Delete the old bundle and the running uulan fails every capture until it
# is restarted; rename it and put the new one in its place and it keeps working. So a bundle
# uulan still runs from is kept as dist/.uulan.app.old-* and removed by a later run once unused.
pids_of() { lsof -t $1/Contents/MacOS/uulan 2>/dev/null | tr '\n' ' ' }
for stale in $DIST/.uulan.app.old-*(N) $APP.old(N); do
  if [[ -z $(pids_of $stale) ]]; then rm -rf $stale; fi
done
running=
if [[ -e $APP ]]; then
  running=$(pids_of $APP)
  prev=$DIST/.uulan.app.old-$(date +%s)
  mv $APP $prev
  mv $tmp $APP
  if [[ -z $running ]]; then rm -rf $prev; fi
else
  mv $tmp $APP
fi
cp $BIN $DIST/.uulan.tmp && mv -f $DIST/.uulan.tmp $DIST/uulan
echo "dist/uulan.app $version ($build), ${UULAN_BUNDLE_ID:-io.github.jizizr.uulan}, $how"
if [[ -n $running ]]; then
  echo "uulan (pid ${running% }) still runs the previous build: quit and reopen it to use this one"
fi
