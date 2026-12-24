#!/bin/bash
# 本机架构的容器和粘贴测试包。不开启官网签名、公证或更新包生成。
set -euo pipefail
cd "$(dirname "$0")/../.."

fail() {
    echo "$*" >&2
    exit 1
}

[[ $(uname -s) == Darwin ]] || fail '沙盒测试版只能在 macOS 上构建。'
identity=${MAS_SANDBOX_IDENTITY:--}
case "$identity" in
    -|"Apple Development:"*) ;;
    *) fail 'MAS_SANDBOX_IDENTITY 只接受 Apple Development: 开头的开发证书名称或 -。' ;;
esac

unset XPASTE_UPDATER XPASTE_PRO XPASTE_DATA_DIR TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
unset APPLE_SIGNING_IDENTITY APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID
unset APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_PATH
export VITE_XPASTE_CHANNEL=mas
configs=(--config src-tauri/tauri.mas.conf.json --config src-tauri/tauri.mas.local.conf.json)
if [[ ${1:-} == mas-store ]]; then
    [[ -f pro/rust/mod.rs && -f pro/web/line.html ]] || fail 'StoreKit 调试需要私有 pro/rust 和 pro/web。'
    export VITE_XPASTE_CHANNEL=mas-store XPASTE_PRO=1
    configs+=(--config src-tauri/tauri.macos.pro.conf.json)
fi
# 受限开发环境下 Swift 无法写入用户级模块缓存。
export CLANG_MODULE_CACHE_PATH="${CLANG_MODULE_CACHE_PATH:-$PWD/target/mas-module-cache}"
export SWIFT_MODULECACHE_PATH="${SWIFT_MODULECACHE_PATH:-$CLANG_MODULE_CACHE_PATH}"
# tauri build 即使在 debug 下也会启用 tauri/custom-protocol，加载内嵌前端。
pnpm tauri build --debug --bundles app --no-sign \
    "${configs[@]}" \
    --features "$VITE_XPASTE_CHANNEL" -- --no-default-features

app="${CARGO_TARGET_DIR:-target}/debug/bundle/macos/xPaste MAS Dev.app"
info="$app/Contents/Info.plist"
python3 -B scripts/mas/metadata.py "$app"
plutil -lint "$info"
[[ $(plutil -extract CFBundleIdentifier raw -o - "$info") == com.xpaste.masdev ]] ||
    fail '测试版 Bundle ID 不匹配。'
if plutil -extract CFBundleURLTypes.0 xml1 -o - "$info" >/dev/null 2>&1; then
    fail '测试版不应注册 URL scheme。'
fi

codesign --force --sign "$identity" --options runtime --timestamp=none \
    --entitlements src-tauri/Entitlements.mas.plist "$app"
codesign --verify --deep --strict --all-architectures "$app"
sandbox=$(codesign -d --entitlements - --xml "$app" |
    plutil -extract 'com\.apple\.security\.app-sandbox' raw -expect bool -o - -)
[[ $sandbox == true ]] || fail '测试版未启用 App Sandbox。'
client=$(codesign -d --entitlements - --xml "$app" |
    plutil -extract 'com\.apple\.security\.network\.client' raw -expect bool -o - -)
[[ $client == true ]] || fail 'WebKit 缺少网络客户端权限。'
echo "$app 通过 Bundle ID、URL、签名和沙盒校验。"
