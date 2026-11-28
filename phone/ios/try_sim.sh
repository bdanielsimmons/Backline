#!/bin/bash
# Backline in the iPhone simulator, with a picture of each screen (target/ios/shots): each is the app started with
# the PC copy's PHONE_* settings (src/lib.rs, pc_hooks), passed through simctl's SIMCTL_CHILD_ ones. The app's log,
# what it printed and any crash report go beside the pictures.
set -u
cd "$(dirname "$0")/.."
OUT="$PWD/target/ios"; SH="$OUT/shots"; rm -rf "$SH"; mkdir -p "$SH"
APP="$OUT/Backline-sim.app"; ID=com.v9studio.backline.practice
TYPE=$(xcrun simctl list devicetypes | grep -oE "com\.apple\.CoreSimulator\.SimDeviceType\.iPhone-1[0-9](-Pro)?\b" | grep -v Max | tail -1)
RT=$(xcrun simctl list runtimes available | grep -oE "com\.apple\.CoreSimulator\.SimRuntime\.iOS-[0-9-]+" | tail -1)
echo "simulator: $TYPE on $RT"
DEV=$(xcrun simctl create backline "$TYPE" "$RT")
xcrun simctl boot "$DEV"
xcrun simctl bootstatus "$DEV" -b > /dev/null
xcrun simctl install "$DEV" "$APP"
DATA=$(xcrun simctl get_app_container "$DEV" $ID data)
OWN="$DATA/Library/Application Support/Backline"
mkdir -p "$OWN" "$DATA/Documents/Standards"
touch "$OWN/MUTE"
# (songs in Backline's Files folder: a few seconds of a chord, made here)
python3 - "$DATA/Documents" <<'PY'
import math, struct, sys, wave
def tone(path, freqs, secs=6):
    with wave.open(path, "wb") as w:
        w.setnchannels(2); w.setsampwidth(2); w.setframerate(44100)
        fr = b"".join(struct.pack("<hh", v, v) for v in (int(6000 * sum(math.sin(2 * math.pi * f * i / 44100) for f in freqs) / len(freqs)) for i in range(44100 * secs)))
        w.writeframes(fr)
d = sys.argv[1]
tone(d + "/Wayne Shorter - Juju (practice).wav", [220, 277.2, 329.6])
tone(d + "/Standards/Autumn Leaves.wav", [196, 246.9, 293.7])
tone(d + "/Standards/Blue Bossa.wav", [261.6, 311.1, 392])
PY
shot() {
  local name=$1 wait=$2; shift 2
  xcrun simctl terminate "$DEV" $ID > /dev/null 2>&1
  env "$@" xcrun simctl launch --stdout="$SH/$name.out.txt" --stderr="$SH/$name.err.txt" "$DEV" $ID > /dev/null
  sleep "$wait"
  xcrun simctl io "$DEV" screenshot "$SH/$name.png" > /dev/null 2>&1 || echo "no picture of $name"
}
shot 1-start 10
shot 2-files 6 SIMCTL_CHILD_PHONE_VIEW=mine SIMCTL_CHILD_PHONE_MINE=2
shot 3-folder 6 SIMCTL_CHILD_PHONE_VIEW=mine SIMCTL_CHILD_PHONE_MINE=2 SIMCTL_CHILD_PHONE_FOLDER=Standards
shot 4-settings 6 SIMCTL_CHILD_PHONE_VIEW=settings
shot 5-search 14 SIMCTL_CHILD_PHONE_VIEW=songs "SIMCTL_CHILD_PHONE_QUERY=juju wayne shorter"
shot 6-youtube 45 SIMCTL_CHILD_PHONE_VIEW=practice SIMCTL_CHILD_PHONE_SONG=soJvqZHSHxk SIMCTL_CHILD_PHONE_PLAY=1
shot 7-metronome 8 SIMCTL_CHILD_PHONE_METRO=on
# (YouTube's challenge script made here from the yt-dlp the app carries and YouTube's current player, then timed in
# the app: GitHub's machines get YouTube's "not a bot" page, so a real download can't be tried from here)
python3 - "$OWN/jstest.js" "$APP/python/yt-dlp.zip" <<'PY' || echo "(no challenge script)"
import json, re, sys, urllib.request, zipfile
out, zp = sys.argv[1], sys.argv[2]
z = zipfile.ZipFile(zp)
lib = z.read("yt_dlp_ejs/yt/solver/lib.min.js").decode()
core = z.read("yt_dlp_ejs/yt/solver/core.min.js").decode()
ua = {"User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15"}
get = lambda u: urllib.request.urlopen(urllib.request.Request(u, headers=ua), timeout=60).read().decode()
pid = re.search(r"player\\?/([0-9a-fA-F]{8})\\?/", get("https://www.youtube.com/iframe_api")).group(1)
player = get(f"https://www.youtube.com/s/player/{pid}/tv-player-ias.vflset/tv-player-ias.js")
data = {"type": "player", "player": player, "requests": [{"type": "n", "challenges": ["BdE-E7PXFI2Yxu1YI"]}, {"type": "sig", "challenges": ["".join(chr(i) for i in range(100))]}], "output_preprocessed": False}
nl = chr(10)
# (where the iPhone's engine stops, if it does: the function it couldn't read, around the place)
diag = r"""(function(){var F=Function;var W=function(){try{return F.apply(this,arguments)}catch(e){var b=String(arguments[arguments.length-1]);var L=b.split('
');var n=(e.line||1)-3;var c=e.column||0;console.log('DIAG '+JSON.stringify({msg:String(e),len:b.length,lines:L.length,line:e.line,col:c,at:L.slice(Math.max(0,n-1),n+2).map(function(l){return l.length>500?l.slice(Math.max(0,c-250),c+250):l}),end:b.slice(-300)}));throw e}};W.prototype=F.prototype;globalThis.Function=W})();"""
open(out, "w", encoding="utf-8").write(diag + nl + lib + nl + "Object.assign(globalThis, lib);" + nl + core + nl + "console.log(JSON.stringify(jsc(" + json.dumps(data) + ")));" + nl)
print("challenge script:", pid, len(player), "chars of player")
PY
shot 8-jstest 150 "SIMCTL_CHILD_PHONE_JSTEST=$OWN/jstest.js"
# (the fonts an iPhone has, for names in other scripts)
find /Library/Developer/CoreSimulator -path "*RuntimeRoot/System/Library/Fonts*" \( -name "*.ttc" -o -name "*.ttf" -o -name "*.otf" \) 2>/dev/null | sed 's#.*RuntimeRoot##' | sort -u > "$SH/fonts.txt"
ls -laR "$OWN/yt-dlp" "$OWN/yt" >> "$SH/files.txt" 2>&1
cp "$OWN/log.txt" "$SH/log.txt" 2>/dev/null || echo "(no log)" > "$SH/log.txt"
ls -la "$DATA/Documents" "$OWN" > "$SH/files.txt" 2>&1
cp ~/Library/Logs/DiagnosticReports/*ackline* "$SH/" 2>/dev/null || true
cp ~/Library/Logs/DiagnosticReports/ios* "$SH/" 2>/dev/null || true
ls -la "$SH"
