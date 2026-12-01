#!/bin/sh
set -eu
cd "$(dirname "$0")"
out=$(mktemp -d)
bundle="$out/Fixture.app/Contents"
mkdir -p "$bundle/MacOS"
cat > "$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Fixture</string>
<key>CFBundleIdentifier</key><string>org.nimble.DeskProbeFixture</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
swiftc Fixture.swift -o "$bundle/MacOS/Fixture"
swiftc DeskProbe.swift -o "$out/desk-probe"
echo "$out"
