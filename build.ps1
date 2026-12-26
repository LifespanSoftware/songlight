# Tests and builds SongLight on Windows, and puts the files to release in dist.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Run {
    $exe, $rest = $args
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "$exe failed with code $LASTEXITCODE" }
}

$nsis = Get-Command makensis -ErrorAction SilentlyContinue
if ($nsis) { $makensis = $nsis.Source } else { $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Rust is missing. See docs/RUNNER.md.' }
if (-not (Test-Path $makensis)) { throw 'NSIS is missing. See docs/RUNNER.md.' }

$target = 'x86_64-pc-windows-msvc'
Run cargo run --locked -p release '--' check
$version = (Run cargo run --locked -q -p release '--' version).Trim()
Run cargo test --locked --workspace
Run cargo build --locked --release --target $target -p songlight

if (Test-Path dist) { Remove-Item dist -Recurse -Force }
New-Item -ItemType Directory dist | Out-Null
Copy-Item "target\$target\release\SongLight.exe", docs\README.txt, THIRD_PARTY_LICENSES.txt dist
Copy-Item LICENSE dist\LICENSE.txt
$dist = Join-Path $PSScriptRoot 'dist'
Run $makensis /V2 "/DVERSION=$version" "/DDIST=$dist" installer.nsi
Compress-Archive dist\SongLight.exe, dist\README.txt, dist\LICENSE.txt, dist\THIRD_PARTY_LICENSES.txt dist\SongLight-Portable.zip

$sums = foreach ($f in 'SongLight-Setup.exe', 'SongLight-Portable.zip') {
    '{0}  {1}' -f (Get-FileHash "dist\$f" -Algorithm SHA256).Hash.ToLower(), $f
}
[IO.File]::WriteAllLines("$dist\SHA256SUMS.txt", $sums)
Write-Host "Built SongLight $version in dist"
