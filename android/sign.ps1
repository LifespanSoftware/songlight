# Signs the Android app with a key that lives only on this PC, never in the repository
# or on GitHub. Android refuses updates signed with a different key, so back it up:
# copy the songlight-signing folder somewhere safe.
$java = Join-Path $tools 'jdk-21.0.13.1+2'
if (-not (Test-Path $java)) {
    $zip = Get-Checked 'https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jdk_x64_windows_hotspot_21.0.13.1_2.zip' 'jdk.zip' SHA256 'bbebea1469996b276683c9299c227b294f85c847039c82633218186a4ad4fbf2'
    Expand-Tool $zip 'jdk-21.0.13.1+2' $java
}
$folder = Join-Path $base 'songlight-signing'
$store = Join-Path $folder 'android.jks'
$secret = Join-Path $folder 'password.txt'
$known = Join-Path $PSScriptRoot 'certificate.txt'

if (-not (Test-Path $store)) {
    if (Test-Path $known) { throw "The Android signing key is missing from $folder. Restore your backup: a new key would stop phones updating." }
    New-Item -ItemType Directory -Force $folder | Out-Null
    $bytes = New-Object byte[] 32
    [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
    [IO.File]::WriteAllText($secret, [BitConverter]::ToString($bytes).Replace('-', ''))
    & "$java\bin\keytool.exe" -genkeypair -keystore $store -storetype PKCS12 -storepass:file $secret -alias songlight -keyalg RSA -keysize 4096 -validity 20000 -dname 'CN=SongLight, O=LifespanSoftware.com'
    if ($LASTEXITCODE -ne 0) { throw 'Could not make the signing key' }
}

$apk = Join-Path $dist 'SongLight-Android.apk'
$jar = Join-Path $PSScriptRoot 'out\apksigner.jar'
& "$java\bin\java.exe" -jar $jar sign --ks $store --ks-key-alias songlight --ks-pass "file:$secret" --v4-signing-enabled false --out $apk (Join-Path $PSScriptRoot 'out\SongLight-unsigned.apk')
if ($LASTEXITCODE -ne 0) { throw 'Could not sign the Android app' }
$print = & "$java\bin\java.exe" -jar $jar verify --print-certs $apk | Select-String 'certificate SHA-256 digest: (\w+)' | ForEach-Object { $_.Matches[0].Groups[1].Value } | Select-Object -First 1
if (-not $print) { throw 'The signed Android app could not be checked' }
Write-Host "Android signing certificate: $print"
if ((Test-Path $known) -and (Get-Content $known -Raw).Trim() -ne $print) { throw 'The Android app was signed with the wrong key' }
