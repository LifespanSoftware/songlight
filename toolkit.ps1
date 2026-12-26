# Puts the build tools in a folder of their own: Rust, a compact C toolchain and
# NSIS. Nothing is installed on the PC, and deleting the folder removes it all.
# Every download is pinned to one version and checked before it is used.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$rust = '1.100.1'
$base = if ($env:RUNNER_TOOL_CACHE) { $env:RUNNER_TOOL_CACHE } else { $env:LOCALAPPDATA }
$tools = Join-Path $base 'songlight-tools'
New-Item -ItemType Directory -Force $tools | Out-Null

function Get-Checked($url, $file, $algorithm, $hash) {
    $path = Join-Path $tools $file
    Write-Host "Downloading $file"
    Invoke-WebRequest $url -OutFile $path -UseBasicParsing -UserAgent 'curl/8'
    $got = (Get-FileHash $path -Algorithm $algorithm).Hash
    if ($got -ne $hash) {
        Remove-Item $path -Force
        throw "$file is not the expected download, so it was deleted ($algorithm $got)"
    }
    $path
}

# Unpacks into a temporary name first, so a stopped download never looks finished.
function Expand-Tool($zip, $inner, $to) {
    $temp = Join-Path $tools 'unpacking'
    if (Test-Path $temp) { Remove-Item $temp -Recurse -Force }
    New-Item -ItemType Directory $temp | Out-Null
    & "$env:SystemRoot\System32\tar.exe" -xf $zip -C $temp
    if ($LASTEXITCODE -ne 0) { throw "Could not unpack $zip" }
    Move-Item (Join-Path $temp $inner) $to
    Remove-Item $temp, $zip -Recurse -Force
}

$gcc = Join-Path $tools 'mingw-16.2.0-r2'
if (-not (Test-Path $gcc)) {
    $zip = Get-Checked 'https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-14.0.0-msvcrt-r2/winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64msvcrt-14.0.0-r2.zip' 'mingw.zip' SHA256 '1b90ec73c96e6905a913746b56fb6b20122422787029810d3afc6a3b440f2322'
    Expand-Tool $zip 'mingw64' $gcc
}

$nsis = Join-Path $tools 'nsis-3.13'
if (-not (Test-Path $nsis)) {
    # NSIS publishes SHA1 only.
    $zip = Get-Checked 'https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip' 'nsis.zip' SHA1 'db14f8af2ea346b786c6ae19343f61aaf5e09b8e'
    Expand-Tool $zip 'nsis-3.13' $nsis
}

$env:RUSTUP_HOME = Join-Path $tools 'rustup'
$env:CARGO_HOME = Join-Path $tools 'cargo'
$env:RUSTUP_TOOLCHAIN = "$rust-x86_64-pc-windows-gnu"
$env:Path = "$env:CARGO_HOME\bin;$gcc\bin;$nsis;$env:Path"
if (-not (Test-Path "$env:RUSTUP_HOME\toolchains\$env:RUSTUP_TOOLCHAIN\bin\cargo.exe")) {
    $setup = Get-Checked 'https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-pc-windows-msvc/rustup-init.exe' 'rustup-init.exe' SHA256 '0dc87b5146cae6cc2f7dd73ba0c44d5937cdbb50b3937d6a5bb3b9a8f303876b'
    & $setup -y --no-modify-path --profile minimal --default-host x86_64-pc-windows-gnu --default-toolchain $rust
    if ($LASTEXITCODE -ne 0) { throw 'Rust did not install' }
    Remove-Item $setup -Force
}
