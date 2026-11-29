#!/bin/bash
# The always-on Mac's loop (.github/workflows/ios-dev.yml): every new commit on the branch iphone is built for the
# simulator and run with phone/ios/dev.sh; the results go to the branch iphone-out (only the latest kept):
# status.txt (the commit, built or not, how long), build.txt (the build's errors), and whatever dev.sh leaves in
# $SH (pictures, log.txt).
set -u
cd "$(dirname "$0")/.."            # phone/
P="$PWD"; ID=com.v9studio.backline.practice
END=$(( $(date +%s) + ${HOURS:-4} * 3600 ))
OUT="$RUNNER_TEMP/out"; mkdir -p "$OUT"
( cd "$OUT" && git init -q && git checkout -q -b iphone-out && git config user.name "backline-dev" && git config user.email "backline-dev@users.noreply.github.com" \
  && git remote add origin "https://x-access-token:${GH_TOKEN}@github.com/${GITHUB_REPOSITORY}.git" )
publish() { ( cd "$OUT" && git add -A && git commit -qm "$1" --allow-empty && git push -qf origin iphone-out ) || echo "couldn't push results"; }

# one simulator for the whole session
TYPE=$(xcrun simctl list devicetypes | grep -oE "com\.apple\.CoreSimulator\.SimDeviceType\.iPhone-1[0-9](-Pro)?\b" | grep -v Max | tail -1)
RT=$(xcrun simctl list runtimes available | grep -oE "com\.apple\.CoreSimulator\.SimRuntime\.iOS-[0-9-]+" | tail -1)
DEV=$(xcrun simctl create backline "$TYPE" "$RT")
xcrun simctl boot "$DEV"; xcrun simctl bootstatus "$DEV" -b > /dev/null
echo "simulator $TYPE on $RT ready"
export DEV ID P

last=""
while [ "$(date +%s)" -lt "$END" ]; do
  git fetch -q origin iphone || { sleep 15; continue; }
  head=$(git rev-parse origin/iphone)
  if [ "$head" != "$last" ]; then
    last="$head"
    git reset -q --hard "$head"
    [ -f ios/STOP ] && { echo "STOP"; break; }
    rm -rf "$OUT"/*; SH="$OUT/shots"; mkdir -p "$SH"; export SH
    t0=$(date +%s)
    if bash ios/build_ios.sh sim > "$OUT/build.txt" 2>&1; then
      built=yes
      APP="$P/target/ios/Backline-sim.app"; export APP
      xcrun simctl terminate "$DEV" $ID > /dev/null 2>&1
      xcrun simctl install "$DEV" "$APP"
      DATA=$(xcrun simctl get_app_container "$DEV" $ID data); export DATA
      OWN="$DATA/Library/Application Support/Backline"; mkdir -p "$OWN" "$DATA/Documents"; touch "$OWN/MUTE"; LOG="$DATA/Documents/log.txt"; export OWN LOG
      : > "$LOG"
      # (at most 15 minutes: macOS has no `timeout`, perl's alarm does it)
      perl -e 'alarm shift; exec @ARGV' 900 bash ios/dev.sh > "$OUT/dev.txt" 2>&1
      cp "$LOG" "$SH/log.txt" 2>/dev/null
    else
      built=no
      grep -E "^error|^warning: unused" -A12 "$OUT/build.txt" | head -150 > "$OUT/errors.txt"
    fi
    printf "commit %s\nbuilt %s\nseconds %s\nat %s\n" "$head" "$built" "$(( $(date +%s) - t0 ))" "$(date -u +%H:%M:%S)" > "$OUT/status.txt"
    publish "results for $head"
    echo "done $head ($built)"
  fi
  sleep 8
done
