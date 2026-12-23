#!/usr/bin/env bash
# build.sh Liar|Gallery [FOLDER]: builds the app into FOLDER or target/desktop-tests, and prints its program.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
name=$1
app="${2:-$here/../../../target/desktop-tests}/$name.app"
sources="$here"
[ "$name" = Liar ] || sources="$here/gallery"
mkdir -p "$app/Contents/MacOS"
swiftc -O -o "$app/Contents/MacOS/$name" "$sources"/*.swift
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>com.agentdesktop.$name</string>
  <key>CFBundleExecutable</key><string>$name</string>
  <key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
codesign --force --sign - "$app" 2>/dev/null
echo "$app/Contents/MacOS/$name"
