#!/bin/bash
# Builds SongLight Box for ordinary PCs and for the Raspberry Pi, into box/out.
set -euo pipefail
cd "$(dirname "$0")/.."
targets=(x86_64-unknown-linux-musl aarch64-unknown-linux-musl)
rustup target add "${targets[@]}"
# Rust brings its own linker, and nothing here needs a C compiler.
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
cargo build --locked --release --no-default-features --features box --bin songlight-box "${targets[@]/#/--target=}"
rm -rf box/out && mkdir box/out
for t in "${targets[@]}"; do cp "target/$t/release/songlight-box" "box/out/songlight-box-${t%%-*}"; done
cp box/install.sh box/out/songlight-box-install.sh
cp box/proxmox.sh box/out/songlight-box-proxmox.sh
(cd box/out && sha256sum songlight-box-* > SHA256SUMS.txt)
