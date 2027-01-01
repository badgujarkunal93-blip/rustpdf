#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $(uname -s) == Darwin ]] || { echo "Build on macOS with Xcode Command Line Tools." >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=11.0
arm=aarch64-apple-darwin
intel=x86_64-apple-darwin
cargo build --locked --release --target "$arm" --target "$intel" --target-dir target
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/image/RustPDF.app"
contents="$app/Contents"
bin="$contents/MacOS/rustpdf"
icons="$stage/RustPDF.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons" dist
lipo -create "target/$arm/release/rustpdf" "target/$intel/release/rustpdf" -output "$bin"
lipo "$bin" -verify_arch arm64 x86_64
cp LICENSE assets/lucide-LICENSE.txt "$contents/Resources/"
for size in 16 32 128 256 512; do
    sips -z "$size" "$size" assets/rustpdf.png --out "$icons/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size*2))" "$((size*2))" assets/rustpdf.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/RustPDF.icns"
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>RustPDF</string>
<key>CFBundleIdentifier</key><string>dev.rustpdf.desktop</string>
<key>CFBundleExecutable</key><string>rustpdf</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>RustPDF.icns</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$contents/Info.plist"
# Local ad hoc signature only. No developer identity or notarization.
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --all-architectures "$app"
ln -s /Applications "$stage/image/Applications"
dmg=dist/RustPDF-macOS-universal.dmg
hdiutil create -ov -volname RustPDF -srcfolder "$stage/image" -format UDZO "$dmg"
hdiutil verify "$dmg"
