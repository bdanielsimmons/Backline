#!/bin/bash
# What the always-on Mac does with each new build (phone/ios/dev_loop.sh gives it DEV, ID, APP, DATA, OWN, SH, P):
# edited for whatever is being worked on. Pictures and notes go in $SH.
shot() {  # shot <name> <seconds> [VAR=value ...]: the app started with these settings, a picture after a while
  local name=$1 wait=$2; shift 2
  xcrun simctl terminate "$DEV" $ID > /dev/null 2>&1
  env "$@" xcrun simctl launch "$DEV" $ID > /dev/null
  sleep "$wait"
  xcrun simctl io "$DEV" screenshot "$SH/$name.png" > /dev/null 2>&1 || echo "no picture of $name"
}
# now: YouTube's challenge script timed in the iPhone's JavaScriptCore
[ -f "$OWN/jstest.js" ] || python3 "$P/ios/jstest.py" "$OWN/jstest.js" "$APP/python/yt-dlp.zip"
shot jstest 25 "SIMCTL_CHILD_PHONE_JSTEST=$OWN/jstest.js"
grep "JS test" "$OWN/log.txt" | cut -c1-1500
