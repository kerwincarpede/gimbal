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
probe="$out/DeskProbe.app/Contents"
mkdir -p "$probe/MacOS"
sed 's/org.nimble.DeskProbeFixture/org.nimble.DeskProbe/;s/>Fixture</>DeskProbe</' "$bundle/Info.plist" > "$probe/Info.plist"
/usr/libexec/PlistBuddy -c 'Add :LSUIElement bool true' "$probe/Info.plist"
swiftc DeskProbe.swift -o "$probe/MacOS/DeskProbe"
codesign --force --sign - "$out/DeskProbe.app"
echo "$out"
