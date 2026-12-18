#!/bin/sh
# Baut das Windows-Release von hmb auf dem Mac (Cross-Compile mit MinGW):
#
#   ./release/make-windows.sh   ->  dist/hmb-<version>-windows-x86_64.zip  (+ .sha256)
#
# Einmalig nötig:
#   rustup target add x86_64-pc-windows-gnu
#   brew install mingw-w64          (liefert x86_64-w64-mingw32-gcc, -windres, -strip)
#
# Das Programm ist nicht signiert: Windows SmartScreen fragt beim ersten Start einmal nach.
set -e
cd "$(dirname "$0")/.."

NAME=hmb
TARGET=x86_64-pc-windows-gnu
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
DIST=dist
WORK=$DIST/work-windows
PKG=$WORK/$NAME-$VERSION-windows-x86_64
ZIP=$DIST/$NAME-$VERSION-windows-x86_64.zip

command -v x86_64-w64-mingw32-gcc > /dev/null || { echo "MinGW fehlt: brew install mingw-w64"; exit 1; }

# 1) build (build.rs embeds icon and version info with windres)
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
  cargo build --release --target $TARGET

# 2) package: the program and a short German readme
rm -rf "$WORK"
mkdir -p "$PKG"
cp target/$TARGET/release/$NAME.exe "$PKG/$NAME.exe"
x86_64-w64-mingw32-strip "$PKG/$NAME.exe"
cp release/windows/LIESMICH.txt "$PKG/LIESMICH.txt"
cp changelog.md "$PKG/changelog.md"

# 3) zip with the folder inside
rm -f "$ZIP"
(cd "$WORK" && zip -qr "../$(basename "$ZIP")" "$(basename "$PKG")")
shasum -a 256 "$ZIP" | tee "$ZIP.sha256"
rm -rf "$WORK"

echo "Fertig: $ZIP"
