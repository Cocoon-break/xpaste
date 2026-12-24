<div align="center">

<img src="docs/brand/xpaste-logo.svg" width="72" alt="xPaste">

# xPaste

**只记得一点点，也找得回来**

macOS 和 Windows 上免费、开源、纯本地的剪切板历史。<br>
截图里的字、文件里的内容、拼音首字母、来源应用、复制时间，都能搜到；<br>
贴回时去格式、多条合并、拼图、切长图，还自带截图、贴图、录屏和划词翻译。

<sub>Pro（官方安装包，试用 14 天）：晾衣绳便签 · 传送带连续粘贴 · AI 搅拌机 · 表情包制作 · 改字</sub>

[![Release](https://img.shields.io/github/v/release/Cocoon-break/xpaste)](https://github.com/Cocoon-break/xpaste/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

[官网](https://xpaste.pctools.top/) · [下载](#下载) · [使用说明](docs/使用说明.md) · [English guide](docs/User-Guide.en.md) · [参与开发](CONTRIBUTING.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/demo-dark.webp">
  <img src="docs/screenshots/demo-light.webp" width="760" alt="xPaste 面板：输入“会议号”，排在最前的是一张截图，命中的是图里识别出的字；输入 hy，标题里的“会议”被找到并标亮；输入“灰度方案”，找到内容里写着这四个字的 md 文件">
</picture>

</div>

## 只记得……

- **截图里有个会议号**：截图和复制的图片在本机识别文字，搜那几个字，截图就排在最前。
- **拼音首字母**：不用切输入法，打 `hy` 找到“会议”，打 `yinhang` 找到“银行”。
- **图里有个二维码**：识别图片时顺带读出二维码，搜码里的几个字就能找到，链接在预览里直接打开。
- **文件里写过的一句话**：txt、md、代码文件的内容也能搜，macOS 上还有 PDF，忘了文件名也找得回来。
- **是从哪个应用复制的**：输入应用名（拼音首字母也行），按 <kbd>Tab</kbd>，只在这个应用的记录里搜。
- **大概是什么时候复制的**：复制频谱从 24 小时一路放大到 10 分钟，在时间里找。

按 <kbd>⌘</kbd> <kbd>Shift</kbd> <kbd>V</kbd>（Windows <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>V</kbd>）唤起，按 <kbd>Enter</kbd> 贴回刚才的应用，按 <kbd>Shift</kbd> <kbd>Enter</kbd> 只贴文字、不带格式；按住 <kbd>⌘</kbd> 点几条，一次按顺序贴出去。嫌面板大，可以在设置里换成只有搜索框和列表的精简模式。几张图能拼成一张贴出去，长截图能切成几张再发。还自带截图、贴图、录屏（仅 macOS）和划词翻译；Pro（14 天试用）另有晾衣绳便签、传送带、搅拌机和表情包制作。全部功能见[使用说明](docs/使用说明.md#功能)。

## 下载

| 系统 | 安装包 |
|---|---|
| macOS 13+ · Apple 芯片 | [xPaste_aarch64.dmg](https://github.com/Cocoon-break/xpaste/releases/latest/download/xPaste_aarch64.dmg) |
| macOS 13+ · Intel | [xPaste_x64.dmg](https://github.com/Cocoon-break/xpaste/releases/latest/download/xPaste_x64.dmg) |
| Windows 10 21H2 / 11 · x64 | [xPaste_x64-setup.exe](https://github.com/Cocoon-break/xpaste/releases/latest/download/xPaste_x64-setup.exe) |

macOS 也可以用 Homebrew：

```sh
brew trust --cask cocoon-break/tap/xpaste
brew install --cask cocoon-break/tap/xpaste
```

macOS 安装包已签名并经过 Apple 公证，第一次打开时系统会确认一次，点“打开”即可。Windows 安装包还没有签名，SmartScreen 提示时点“更多信息 → 仍要运行”。权限和系统要求见[使用说明](docs/使用说明.md#下载安装)。

## 数据只在你的电脑上

没有账号，没有云同步，也没有使用统计。会联网的只有三件事：

- **你手动发起的 AI 操作**：翻译只发送要翻译的那一段文字；Pro 的搅拌机、表情包制作只在你按下时，把要处理的文字和图片发到你自己配置的接口；改字在本机改时不联网，用 AI 写时才把那行字周围的一块图和文字发到你配置的接口。系统翻译不出本机。
- **检查更新**：每天查一次有没有新版本（官方安装包问 xPaste 官网，从源码编译的问 GitHub），请求里只有版本号和平台，不带任何内容和标识；可以在设置里关掉。有新版本时先问你，同意后才下载安装。
- **Pro 授权**：激活了 xPaste Pro 的，激活时和之后每天一次向授权服务核对授权，只发送授权码、设备哈希（不可逆）、电脑名和应用版本；没有授权码就不发任何请求。

片段的自动展开默认关闭，开了也只在内存里比对关键词，打的字不落盘、不进日志。检查更新和授权核对都不带剪切板内容。代码全部开源，网络请求和日志写了什么，都可以自己看。

## 参与开发

开发环境、目录结构、分支流程与发版见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 许可证

[MIT](LICENSE)
