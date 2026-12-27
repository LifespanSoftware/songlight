#!/bin/bash
# Builds the app, unsigned, with the Android SDK's own tools and no other libraries.
# Needs ANDROID_HOME and a JDK. The result is android/out/SongLight-unsigned.apk.
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n '/^name = "songlight"/,/^version/s/^version = "\(.*\)"/\1/p' ../Cargo.toml)
IFS=. read -r a b c <<< "$version"
tools=$(ls -d "$ANDROID_HOME"/build-tools/3[5-9]* | grep -v rc | sort -V | tail -1)
platform=$(ls -d "$ANDROID_HOME"/platforms/android-3[6-9]* | sort -V | tail -1)
api=36
echo "SongLight $version, ${platform##*/}, for Android API $api, build tools ${tools##*/}"
rm -rf out && mkdir -p out/classes out/gen out/dex
"$tools/aapt2" compile --dir res -o out/res.zip
"$tools/aapt2" link -o out/app.apk -I "$platform/android.jar" --manifest AndroidManifest.xml -A assets --java out/gen \
  --min-sdk-version 26 --target-sdk-version "$api" --version-name "$version" --version-code $((a * 1000000 + b * 1000 + c)) out/res.zip
javac -Xlint:all,-options,-deprecation,-serial -Werror -source 11 -target 11 -encoding UTF-8 -classpath "$platform/android.jar" -d out/classes $(find src out/gen -name '*.java')
"$tools/d8" --release --min-api 26 --lib "$platform/android.jar" --output out/dex $(find out/classes -name '*.class')
(cd out/dex && zip -q -X ../app.apk classes.dex)
"$tools/zipalign" -f -p 4 out/app.apk out/SongLight-unsigned.apk
cp "$tools/lib/apksigner.jar" out/
