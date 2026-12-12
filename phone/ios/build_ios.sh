#!/bin/bash
# The iPhone app, built on a Mac (GitHub's: .github/workflows/ios.yml): phone/ios/build_ios.sh [sim]
#   sim: for the simulator, target/ios/Backline-sim.app; else for iPhones, target/ios/backline-iphone.ipa, unsigned: the
#   sideloading app (SideStore, AltStore) signs it with the person's own Apple ID as it installs it.
set -euo pipefail
cd "$(dirname "$0")/.."
SIM=0; [ "${1:-}" = sim ] && SIM=1
OUT="$PWD/target/ios"; mkdir -p "$OUT"
# (an always-on Mac started before dev_loop.sh used perl calls `timeout`, which macOS lacks: a stand-in for it)
if [ -n "${GITHUB_ACTIONS:-}" ] && ! command -v timeout > /dev/null; then
  printf '#!/bin/bash
t=$1; shift; exec perl -e "alarm shift; exec @ARGV" "$t" "$@"
' > "$(brew --prefix)/bin/timeout" && chmod +x "$(brew --prefix)/bin/timeout"
fi
BUILD="${BACKLINE_BUILD:-0}"
# (the app's own version, the same as its CFBundleVersion, and its day: it compares the version with the site's newest
# to offer an update, src/updates.rs; 0, a build by hand, doesn't look)
export PHONE_VERSION="$BUILD"
export PHONE_DATE="$(date +'%b %e, %Y' | tr -s ' ')"
if [ $SIM = 1 ]; then
  T=aarch64-apple-ios-sim; SDK=iphonesimulator; PLAT=iPhoneSimulator; APP="$OUT/Backline-sim.app"; CT=arm64-apple-ios15.0-simulator
else
  T=aarch64-apple-ios; SDK=iphoneos; PLAT=iPhoneOS; APP="$OUT/Payload/Backline.app"; CT=arm64-apple-ios15.0
fi
export IPHONEOS_DEPLOYMENT_TARGET=15.0
SDKP="$(xcrun --sdk $SDK --show-sdk-path)"
# (YouTube's player-code engine has its bindings made for the phone, from the phone's own headers)
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
# (clang's own name for the target: it doesn't know Rust's "-sim")
export BINDGEN_EXTRA_CLANG_ARGS="--target=$CT --sysroot=$SDKP"
cargo build --release --target $T --example ios
BIN="target/$T/release/examples/ios"

rm -rf "$APP"; mkdir -p "$APP"
cp "$BIN" "$APP/Backline"
sed -e "s/@BUILD@/$BUILD/g" ios/Info.plist > "$APP/Info.plist"
/usr/libexec/PlistBuddy -c "Add :CFBundleSupportedPlatforms array" -c "Add :CFBundleSupportedPlatforms:0 string $PLAT" "$APP/Info.plist"
# the icon and the launch screen's colour (Studio's), put in by Xcode's own tool
A="$OUT/assets/Assets.xcassets"; rm -rf "$OUT/assets"; mkdir -p "$A/AppIcon.appiconset" "$A/LaunchBg.colorset"
cp ios/AppIcon.png "$A/AppIcon.appiconset/"
echo '{"info":{"author":"xcode","version":1}}' > "$A/Contents.json"
echo '{"images":[{"filename":"AppIcon.png","idiom":"universal","platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}' > "$A/AppIcon.appiconset/Contents.json"
echo '{"colors":[{"color":{"color-space":"srgb","components":{"red":"0.082","green":"0.086","blue":"0.067","alpha":"1.000"}},"idiom":"universal"}],"info":{"author":"xcode","version":1}}' > "$A/LaunchBg.colorset/Contents.json"
xcrun actool "$A" --compile "$APP" --platform $SDK --minimum-deployment-target 15.0 --app-icon AppIcon \
  --target-device iphone --output-partial-info-plist "$OUT/assets/icon.plist" --output-format human-readable-text | grep -iE "error|warning" || true
/usr/libexec/PlistBuddy -c "Merge $OUT/assets/icon.plist" "$APP/Info.plist"
# Python, for yt-dlp (an iPhone runs no programs, so it runs inside the app: src/pyrun.rs), from the iPhone build
# Python's makers publish
PYV=3.14; PYB=b14
# (kept outside target/, which the build cache trims; whole only once .done is written)
PY="$HOME/.cache/backline-ios/py-$PYV-$PYB"
if [ ! -f "$PY/.done" ]; then
  rm -rf "$PY"; mkdir -p "$PY"
  curl -sfL "https://github.com/beeware/Python-Apple-support/releases/download/$PYV-$PYB/Python-$PYV-iOS-support.$PYB.tar.gz" | tar xz -C "$PY"
  touch "$PY/.done"
fi
X="$PY/Python.xcframework"
if [ $SIM = 1 ]; then SLICE=ios-arm64_x86_64-simulator; else SLICE=ios-arm64; fi
mkdir -p "$APP/Frameworks" "$APP/python/lib"
rsync -a --exclude Headers "$X/$SLICE/Python.framework" "$APP/Frameworks/"
rsync -a --exclude 'libpython*.dylib' "$X/lib/" "$APP/python/lib/"
rsync -a --exclude 'libpython*.dylib' "$X/$SLICE/lib-arm64/" "$APP/python/lib/"
L="$APP/python/lib/python$PYV"
# (what yt-dlp doesn't need: Python's tests, its editor, Tk...)
(cd "$L" && rm -rf test idlelib tkinter turtledemo turtle.py ensurepip pydoc_data venv __phello__ _pyrepl unittest/test)
rm -f "$L"/lib-dynload/_test* "$L"/lib-dynload/xxlimited* "$L"/lib-dynload/_xxtestfuzz* "$L"/lib-dynload/_ctypes_test* "$L"/lib-dynload/xxsubtype*
# each of Python's binary modules as a framework (the one form an iPhone loads code in), with a .fwork note where it
# was, which Python follows
for so in "$L"/lib-dynload/*.so; do
  m=$(basename "$so" | cut -d. -f1)
  fw="$APP/Frameworks/$m.framework"; mkdir -p "$fw"
  cp "$X/build/iOS-dylib-Info-template.plist" "$fw/Info.plist"
  plutil -replace CFBundleExecutable -string "$m" "$fw/Info.plist"
  plutil -replace CFBundleIdentifier -string "com.v9studio.backline.practice.$(echo "$m" | tr _ -)" "$fw/Info.plist"
  plutil -replace CFBundleSupportedPlatforms -json "[\"$PLAT\"]" "$fw/Info.plist"
  mv "$so" "$fw/$m"
  echo "Frameworks/$m.framework/$m" > "${so%.so}.fwork"
  echo "python/lib/python$PYV/lib-dynload/$(basename "${so%.so}").fwork" > "$fw/$m.origin"
done
# the certificates downloads are checked against, and yt-dlp itself (its newest release; the app updates it)
curl -sfL -o "$APP/python/cacert.pem" https://curl.se/ca/cacert.pem
YT=$(curl -sfI https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp | tr -d '\r' | awk 'tolower($1)=="location:" {print $2}')
curl -sfL -o "$APP/python/yt-dlp.zip" "$YT"
echo "$YT" | sed -E 's#.*/download/([^/]+)/.*#\1#' > "$APP/python/yt-dlp.version"
echo "Python $PYV ($(du -sh "$APP/python" | cut -f1) of files, $(ls -d "$APP"/Frameworks/*.framework | wc -l | tr -d ' ') frameworks), yt-dlp $(cat "$APP/python/yt-dlp.version")"

# (signed for this Mac alone: the simulator wants it, and a sideloading app signs it again for a phone)
for fw in "$APP"/Frameworks/*.framework; do codesign --force --sign - --timestamp=none "$fw"; done
codesign --force --sign - --timestamp=none "$APP"
if [ $SIM = 0 ]; then
  (cd "$OUT" && rm -f backline-iphone.ipa && zip -qry backline-iphone.ipa Payload)
  ls -la "$OUT/backline-iphone.ipa" | awk '{print "built: backline-iphone.ipa (" int($5/1048576) " MB)"}'
else
  echo "built: $APP"
fi
