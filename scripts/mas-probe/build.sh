#!/bin/bash
# 沙盒实验用独立的签名参数，避免误用官网版的发布证书。
set -euo pipefail
cd "$(dirname "$0")/../.."
if [[ $(uname -s) != Darwin ]]; then
    echo '沙盒实验只能在 macOS 上构建。' >&2
    exit 1
fi

src=scripts/mas-probe
out=target/mas-probe
identity=${MAS_PROBE_IDENTITY:--}
mkdir -p "$out"
xcrun clang -fobjc-arc -Wall -Wextra -mmacosx-version-min=13.0 \
    -arch arm64 -arch x86_64 -framework Cocoa -framework ApplicationServices \
    "$src/main.m" -o "$out/Probe"
"$out/Probe" --self-test

build_probe() {
    local app="$out/$1.app" id="com.xpaste.masprobe.$2"
    local contents="$app/Contents" arch archs sandbox
    mkdir -p "$contents/MacOS"
    install -m 755 "$out/Probe" "$contents/MacOS/Probe"
    cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>$id</string>
    <key>CFBundleName</key><string>$1</string>
    <key>CFBundleExecutable</key><string>Probe</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>13.0</string>
</dict>
</plist>
PLIST
    plutil -lint "$contents/Info.plist"
    codesign --force --sign "$identity" --options runtime --timestamp=none \
        --entitlements "$src/Sandbox.plist" "$app"
    codesign --verify --strict --all-architectures "$app"
    archs=$(lipo -archs "$contents/MacOS/Probe")
    for arch in arm64 x86_64; do
        if [[ " $archs " != *" $arch "* ]]; then
            echo "$app 缺少 $arch 架构" >&2
            exit 1
        fi
        if ! sandbox=$(codesign -d --arch "$arch" --entitlements - --xml "$app" |
            plutil -extract 'com\.apple\.security\.app-sandbox' raw -expect bool -o - -) ||
            [[ $sandbox != true ]]; then
            echo "$app ($arch) 未启用沙盒" >&2
            exit 1
        fi
    done
    echo "$app 通过双架构、签名和沙盒校验。"
}

build_probe Sender sender
build_probe Receiver receiver
