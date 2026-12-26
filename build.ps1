# Tests and builds SongLight on Windows, and puts the files to release in dist.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

function Run {
    $exe, $rest = $args
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "$exe failed with code $LASTEXITCODE" }
}

# Find every tool first, so anything missing is reported together.
function Find($name, $places) {
    $found = Get-Command $name -ErrorAction SilentlyContinue
    if ($found) { return $found.Source }
    $places | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}
$x86 = ${env:ProgramFiles(x86)}
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$cargo = Find cargo "$cargoHome\bin\cargo.exe"
$makensis = Find makensis "$x86\NSIS\makensis.exe"
$vswhere = "$x86\Microsoft Visual Studio\Installer\vswhere.exe"
$cpp = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationVersion }
$sdk = Test-Path "$x86\Windows Kits\10\Lib\*\um\x64\kernel32.lib"

$missing = @()
if (-not $cargo) { $missing += 'Rust' }
if (-not $cpp) { $missing += 'Visual Studio C++ build tools' }
if (-not $sdk) { $missing += 'Windows SDK' }
if (-not $makensis) { $missing += 'NSIS' }
if ($env:GITHUB_ACTIONS -and -not (Get-Command gh -ErrorAction SilentlyContinue)) { $missing += 'GitHub CLI' }
if ($missing) { throw "Missing on this PC: $($missing -join ', '). See docs/RUNNER.md." }
$env:Path = "$(Split-Path $cargo);$env:Path"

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
