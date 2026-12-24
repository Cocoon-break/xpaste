"""在 Tauri 生成应用之后、签名前写入商店专用的版本号和本地化权限说明。"""
import json
from pathlib import Path
import plistlib
import re
import sys

TAURI = Path(__file__).resolve().parents[2] / "src-tauri"


def store_version():
    version = json.loads((TAURI / "tauri.mas.conf.json").read_text())["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("商店内部版本号应为三段整数")
    return version


def prepare_bundle(app):
    contents = app / "Contents"
    path = contents / "Info.plist"
    info = plistlib.loads(path.read_bytes())
    version = store_version()
    if info.get("CFBundleShortVersionString") != version:
        raise ValueError(f"商店内部版本号应为 {version}")
    if info.get("LSApplicationCategoryType") != "public.app-category.productivity":
        raise ValueError("商店应用类别应为 Productivity")
    # Tauri 使用三段版本号，商店展示版本省略末尾为零的补丁号。
    short = version.removesuffix(".0")
    info["CFBundleShortVersionString"] = short
    info["CFBundleDevelopmentRegion"] = "en"
    descriptions = json.loads((TAURI / "mas-permissions.json").read_text())
    info["CFBundleLocalizations"] = list(descriptions)
    info.update(descriptions["en"])
    for language, strings in descriptions.items():
        if strings.keys() != descriptions["en"].keys() or not all(strings.values()):
            raise ValueError(f"{language} 权限说明不完整")
        folder = contents / "Resources" / f"{language}.lproj"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "InfoPlist.strings").write_bytes(plistlib.dumps(strings, fmt=plistlib.FMT_BINARY))
    path.write_bytes(plistlib.dumps(info))
    return short


if __name__ == "__main__":
    prepare_bundle(Path(sys.argv[1]))
