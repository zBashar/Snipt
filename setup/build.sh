#!/bin/bash
# Builds build/Snipt-Setup.exe from build/snipt.exe, which ../build.sh makes. The version is the one of the program.
set -e
cd "$(dirname "$0")"
T=x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix RUSTFLAGS="-C target-feature=+crt-static"
export SETUP_VERSION=${SETUP_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)}
export SETUP_ICON=../res/snipt.ico
cargo build --release --target $T
python3 pack.py target/$T/release/Setup.exe ../build/Snipt-Setup.exe ../build/snipt.exe
