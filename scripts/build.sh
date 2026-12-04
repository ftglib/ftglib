#!/bin/sh
set -eu
ftg_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
ftg_output=${1:-"$ftg_root/dist"}
ftg_home=$(python3 -c 'from pathlib import Path; print(Path.home())')
ftg_cargo=${CARGO_HOME:-"$ftg_home/.cargo"}
ftg_rustup=${RUSTUP_HOME:-"$ftg_home/.rustup"}
ftg_flags="--remap-path-prefix=$ftg_home=/host --remap-path-prefix=$ftg_root=/src --remap-path-prefix=$ftg_cargo=/deps --remap-path-prefix=$ftg_rustup=/toolchain"
export RUSTFLAGS="$ftg_flags"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export MACOSX_DEPLOYMENT_TARGET=14.0

if [ -e "$ftg_output" ]; then
    echo 'Choose a new SDK output folder.' >&2
    exit 1
fi
mkdir -p "$ftg_output/lib" "$ftg_output/bin" "$ftg_output/include" "$ftg_output/examples"

for ftg_target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --locked --release --manifest-path "$ftg_root/Cargo.toml" --target "$ftg_target"
done

xcrun lipo -create "$ftg_root/target/aarch64-apple-darwin/release/libftg.a" "$ftg_root/target/x86_64-apple-darwin/release/libftg.a" -output "$ftg_output/lib/ftglib.a"
xcrun lipo -create "$ftg_root/target/aarch64-apple-darwin/release/ftg" "$ftg_root/target/x86_64-apple-darwin/release/ftg" -output "$ftg_output/bin/ftg"
codesign --force --sign - --identifier ftg --timestamp=none "$ftg_output/bin/ftg"
cp "$ftg_root/include/ftg.h" "$ftg_root/include/module.modulemap" "$ftg_output/include/"
cp "$ftg_root/examples/client.c" "$ftg_output/examples/"
cp "$ftg_root/README.md" "$ftg_root/AGENTS.md" "$ftg_root/CONVERSION_GUIDE.md" "$ftg_root/FORMAT.md" "$ftg_root/API.md" "$ftg_output/"
python3 "$ftg_root/scripts/notices.py" "$ftg_root/Cargo.toml" "$ftg_output/THIRD_PARTY_NOTICES.txt"
if [ -n "${FTG_DENY_FILE:-}" ]; then
    python3 "$ftg_root/scripts/audit.py" "$ftg_output" --deny-file "$FTG_DENY_FILE"
else
    python3 "$ftg_root/scripts/audit.py" "$ftg_output"
fi
echo "$ftg_output"
