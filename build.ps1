# Tests and builds SongLight on Windows, and puts the files to release in dist.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
. .\toolkit.ps1

function Run {
    $exe, $rest = $args
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "$exe failed with code $LASTEXITCODE" }
}

$target = 'x86_64-pc-windows-gnu'
Run cargo run --locked -p release '--' check
$version = (Run cargo run --locked -q -p release '--' version).Trim()
Run cargo test --locked --workspace
Run cargo build --locked --release --target $target -p songlight

if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null
Copy-Item "target\$target\release\SongLight.exe", docs\README.txt, THIRD_PARTY_LICENSES.txt dist
Copy-Item LICENSE dist\LICENSE.txt
$dist = Join-Path $PSScriptRoot 'dist'
Run makensis /V2 "/DVERSION=$version" "/DDIST=$dist" installer.nsi
Compress-Archive dist\SongLight.exe, dist\README.txt, dist\LICENSE.txt, dist\THIRD_PARTY_LICENSES.txt dist\SongLight-Portable.zip

# The release workflow builds the Android app elsewhere and puts it here to be signed.
$files = @('SongLight-Setup.exe', 'SongLight-Portable.zip')
if (Test-Path android\out\SongLight-unsigned.apk) {
    . .\android\sign.ps1
    $files += 'SongLight-Android.apk'
}

# The same goes for SongLight Box, for Raspberry Pi and Proxmox.
if (Test-Path box\out\songlight-box-x86_64) {
    Copy-Item box\out\songlight-box-* dist
    $files += (Get-ChildItem dist\songlight-box-*).Name
}

$sums = foreach ($f in $files) {
    '{0}  {1}' -f (Get-FileHash "dist\$f" -Algorithm SHA256).Hash.ToLower(), $f
}
# Linux line ends, as SongLight Box reads this too.
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", ($sums -join "`n") + "`n")
[Console]::OutputEncoding = [Text.Encoding]::UTF8
[IO.File]::WriteAllLines("$dist\notes.md", [string[]](Run cargo run --locked -q -p release '--' notes))
Write-Host "Built SongLight $version in dist"
