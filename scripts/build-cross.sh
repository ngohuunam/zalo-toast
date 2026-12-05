#!/usr/bin/env bash
# Reproduce the VM cross-build: Linux unit tests, then the Windows
# x86_64 release executable via the self-contained toolchain under
# ~/workspace/tools (rustup + llvm-mingw; see .cargo/config.toml).
set -euo pipefail
cd "$(dirname "$0")/.."

export RUSTUP_HOME="$HOME/workspace/tools/rustup"
export CARGO_HOME="$HOME/workspace/tools/cargo"
export PATH="$HOME/workspace/tools/cargo/bin:$HOME/workspace/tools/llvm-mingw/bin:$PATH"
# The VM reaches crates.io / GitHub only through its filtering proxy.
export http_proxy="http://198.19.0.1:3128"
export https_proxy="http://198.19.0.1:3128"
# /tmp is a small tmpfs on this VM; keep all build scratch in tools/.
export TMPDIR="$HOME/workspace/tools/tmp"
mkdir -p "$TMPDIR"

cargo test
cargo build --release --target x86_64-pc-windows-gnu

exe="target/x86_64-pc-windows-gnu/release/zrust-notify-cpui.exe"
ls -la "$exe"
sha256sum "$exe"
