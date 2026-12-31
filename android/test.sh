#!/bin/bash
# Tests the app's connection code against the real connector, without a phone.
set -e
cd "$(dirname "$0")/.."
out=$(mktemp -d)
javac -d "$out" android/src/com/lifespansoftware/songlight/{Crypto,Link,Envelope,Errors}.java android/test/{LinkTest,ErrorsTest}.java
java -cp "$out" com.lifespansoftware.songlight.ErrorsTest 2> "$out/crash.log"
cargo build -q --example headless
./target/debug/examples/headless > "$out/pc.log" & pc=$!
trap 'kill $pc; rm -rf "$out"' EXIT
sleep 3
java -cp "$out" com.lifespansoftware.songlight.LinkTest "$(sed -n 's/^CODE //p' "$out/pc.log")"
grep -q 'beats 1[89] bpm Some(120' "$out/pc.log" || grep -q 'beats 2[01] bpm Some(120' "$out/pc.log" || { echo "FAIL  hears 120 BPM"; tail -3 "$out/pc.log"; exit 1; }
echo "ok    hears 120 BPM"
kill $pc; wait $pc 2> /dev/null || true
BOX=1 ./target/debug/examples/headless > "$out/box.log" & pc=$!
sleep 2
java -cp "$out" com.lifespansoftware.songlight.LinkTest BOX
