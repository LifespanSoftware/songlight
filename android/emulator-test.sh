#!/bin/bash
# Runs the app on an emulator against the real connector: pairs, controls the lights and
# follows a song. Screenshots go to android/out/shots. Expects build.sh to have run.
set -euo pipefail
cd "$(dirname "$0")"
tools=$(ls -d "$ANDROID_HOME"/build-tools/3[5-9]* | grep -v rc | sort -V | tail -1)
platform=$(ls -d "$ANDROID_HOME"/platforms/android-36* | sort -V | tail -1)
app=com.lifespansoftware.songlight
mkdir -p out/shots out/player

"$tools/aapt2" link -o out/player.apk -I "$platform/android.jar" --manifest test/player/AndroidManifest.xml --min-sdk-version 26 --target-sdk-version 35
javac -source 11 -target 11 -nowarn -classpath "$platform/android.jar" -d out/player test/player/Player.java
"$tools/d8" --min-api 26 --lib "$platform/android.jar" --output out/player $(find out/player -name '*.class')
(cd out/player && zip -q ../player.apk classes.dex)
rm -f out/test.keystore
keytool -genkeypair -keystore out/test.keystore -storepass testing -alias t -keyalg RSA -dname CN=test 2>/dev/null
for a in player SongLight-unsigned; do
  "$tools/zipalign" -f 4 out/$a.apk out/$a.aligned
  "$tools/apksigner" sign --ks out/test.keystore --ks-pass pass:testing --out out/$a-test.apk out/$a.aligned
  adb install -r out/$a-test.apk
done

../target/debug/examples/headless > out/pc.log & pc=$!
trap 'kill $pc; adb logcat -d -s AndroidRuntime:E chromium:* > out/shots/logcat.txt; cp out/pc.log out/shots/' EXIT
sleep 3
code=$(sed -n 's/^CODE //p' out/pc.log)

# Also printed small in the log, for reading where artifacts can't be downloaded.
shot() {
  adb exec-out screencap -p > "out/shots/$1.png"
  ffmpeg -v error -y -i "out/shots/$1.png" -vf scale=300:-1 -q:v 7 "out/shots/$1.jpg" && echo "SHOT $1 $(base64 -w0 "out/shots/$1.jpg")"
}
fail() { echo "FAIL  $1"; shot fail; tail -5 out/pc.log; adb logcat -d -s AndroidRuntime:E chromium:E | tail -30
  adb exec-out cat /sdcard/ui.xml | grep -oE '(text|content-desc)="[^"]+"' | head -40; exit 1; }
# Presses whatever has this text, scrolling down and then up to find it.
tap() {
  for try in $(seq 22); do
    adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1 || true
    at=$(adb exec-out cat /sdcard/ui.xml | python3 -c '
import html, re, sys
want, bar = sys.argv[1], 0
found = []
for n in re.findall(r"<node[^>]*>", sys.stdin.read()):
    t, d = (html.unescape(re.search(k + r"=\"([^\"]*)\"", n).group(1)) for k in (" text", " content-desc"))
    a, b, c, e = map(int, re.search(r"bounds=\"\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]", n).groups())
    if "Blackout" in (t, d): bar = e + 40
    if want in (t, d) and c > a and e > b: found.append(((a + c) // 2, (b + e) // 2))
# The bar along the top covers whatever has scrolled under it, except its own button.
for x, y in found:
    if y > bar or want == "Blackout": print(x, y); break' "$1")
    if [ -n "$at" ]; then adb shell input tap $at; sleep 1; return; fi
    if [ "$try" -gt 11 ]; then adb shell input swipe 1060 900 1060 1700 400
    elif [ "$try" -gt 4 ]; then adb shell input swipe 1060 1700 1060 1100 400; fi
    sleep 1
  done
  fail "nothing on screen says: $1"
}
pc_says() { for _ in $(seq 20); do tail -1 out/pc.log | grep -qE "$1" && { echo "ok    $2"; return; }; sleep 1; done; fail "$2"; }

adb shell am start -W -n $app/.MainActivity > /dev/null
sleep 6; shot 1-find
tap "Enter an address"
adb shell input text 10.0.2.2
tap Next
adb shell input text "$code"
pc_says '", true\)\]' "pairs with the code and connects"
sleep 2; shot 2-connected
tap Colour
pc_says 'mode Colour' "switches to Colour"
tap Blue
pc_says 'colours \[\[0, 0, 255\]' "turns the lights blue"
sleep 2; shot 3-blue
tap "Light shows"
tap Ocean
pc_says 'mode Show effect .* show ocean' "plays a light show"
sleep 2; shot 3-shows
tap Automatic
tap Chase
pc_says 'mode Auto effect Chase' "chooses an effect"

adb shell cmd notification allow_listener $app/$app.SongAccess
adb shell pm grant $app android.permission.RECORD_AUDIO
adb shell pm grant $app android.permission.POST_NOTIFICATIONS
adb shell input swipe 500 1700 500 300 300; sleep 1
tap "Lights follow what this phone plays"
adb shell am start -n songlight.testplayer/.Player --es title First --ei colour -65536 > /dev/null
pc_says 'song Some\("First / Test Artist / Test Player on .* cover true / \[\[255, [0-9]{1,2}, [0-9]{1,2}\]' "follows a song from another app, with its colour"
pc_says 'hearing true' "sends the beat from the microphone"
adb shell input keyevent KEYCODE_POWER; sleep 20
adb shell am start -n songlight.testplayer/.Player --es title Second --ei colour -16776961 > /dev/null
pc_says 'song Some\("Second .* \[\[[0-9]{1,2}, [0-9]{1,2}, 255\]' "keeps following with the screen off"
adb shell input keyevent KEYCODE_WAKEUP; adb shell wm dismiss-keyguard; sleep 1
adb shell am start -n $app/.MainActivity > /dev/null; sleep 4; shot 4-following
tap Pause
pc_says 'song Some\("Second .* playing false' "pauses this phone's own player"
adb shell cmd statusbar expand-notifications; sleep 2; shot 5-notification; adb shell cmd statusbar collapse; sleep 1
tap Blackout || true
pc_says 'blackout true' "blacks out"
for _ in 1 2 3 4 5 6; do adb shell input swipe 500 1900 500 300 200; done; sleep 1
tap "Report a problem"
sleep 1; shot 6-report
adb shell uiautomator dump /sdcard/ui.xml > /dev/null 2>&1; adb exec-out cat /sdcard/ui.xml | grep -q "SongLight error report" || fail "shows the error report before it's sent"
echo "ok    shows the error report before it's sent"
adb logcat -d -s AndroidRuntime:E | grep -q "Process: $app" && fail "the app crashed" || echo "ok    no crashes"
