# 参与开发

欢迎提 Issue 和 Pull Request。下面是本地开发、提交改动和发版需要知道的事。

## 环境要求

- Node.js 和 pnpm（版本见 `package.json` 的 `packageManager`）。CI 用 Node 25；Node 25 已于 2026-06 停止维护，下一次升级选 24 LTS 或 26。
- Rust ≥ 1.90（`rustup` 安装，需要 `rustfmt`、`clippy`）。
- macOS 13+ 或 Windows 10 21H2 / 11。Tauri 的系统依赖见 [Tauri 前置条件](https://tauri.app/start/prerequisites/)。
- 在 macOS 上构建需要 macOS 26 及以上的 SDK（Xcode 26+ 或对应的 Command Line Tools）：系统翻译的 Swift 桥接要编译 Translation 框架的接口（规格说明 M26 规则 7）。CI 的 macOS 任务会选用 Xcode 26 及以上。编出的应用仍支持 macOS 13：`Translation` 与下载语言包用到的 `_Translation_SwiftUI` 都是弱链接，SwiftUI、AppKit 正常链接（`crates/xpaste-platform/build.rs`），改链接方式后用 `otool -L` 确认这两项仍是 weak。

## 常用命令

统一通过 `make` 操作，CI 跑的是同样的目标，`make help` 列出全部：

```sh
make install       # 安装依赖
make dev-isolated  # 开发运行，数据目录隔离在 .xpaste-dev/，开启唤起与搜索计时（推荐，不碰你真实的剪切板历史）
make dev           # 开发运行，使用真实数据目录
make check         # 提交前全量检查：格式、clippy、Rust + 前端单元测试、前端构建
make test          # 只跑单元测试
make measure       # macOS 性能与可靠性测量（先 make release-app；离开电脑时运行，约 15 分钟；终端要有“辅助功能”权限，脚本用 osascript 发按键）
make release       # 打发布包（本地默认不签名，见“签名与公证”），收拢到 target/installers/
make release-x64   # 在 Apple 芯片 Mac 上打 Intel 版 .dmg（需 rustup target add x86_64-apple-darwin；装了之后 make release 也会顺带打）
make release-win   # 在 macOS 上交叉打 Windows 安装程序（见下文）
```

测健康管家（M35）不用干等：开发构建（`make dev-isolated`）的设置“健康”里，休息、喝水间隔多了 1 / 2 / 5 分钟，“离开多久算休息过”多了 1 分钟，“10 分钟后”和没人理自动收起后的再来也缩到不超过间隔。这些只在开发构建里有，后端校验也只在开发构建放行，正式安装包和规格说明的选项不变（设计文档 §8 第 8 条）。

## Mac App Store 沙盒实验

- `make mas-probe` 构建两个独立的[按键收发实验应用](scripts/mas-probe/README.md)，不读取剪贴板。
- `make mas-sandbox` 在 macOS 上构建本机架构的免费测试版，产物在 `target/debug/bundle/macos/xPaste MAS Dev.app`。默认临时签名，可通过 `MAS_SANDBOX_IDENTITY` 指定 Apple Development 证书。此命令不安装、不上传。普通构建保留默认的 `direct` feature。
- `make mas-store` 需要私有 `pro/`，编译带 StoreKit 的开发版。与免费测试版共用上述路径、容器和开发签名选项，重新构建会覆盖上一次的测试包。用 Xcode 的 Run scheme 指向该应用，并选择私有仓库的 `.storekit` 配置进行本地测试。临时签名不能代替 App Store Connect 沙盒验收。
- 测试版使用 `com.xpaste.masdev`，数据位于 `~/Library/Containers/com.xpaste.masdev/Data/Library/Application Support/com.xpaste.masdev/`。不读取官网历史，不使用 `XPASTE_DATA_DIR`。两版会争用全局快捷键，测试时请退出官网版。
- 应用首次启动先询问是否记录历史，完成引导后才开始监听。用无敏感内容的测试文本检查复制、重启持久化、无授权时仅复制和授权后直接粘贴。Sender 的辅助功能授权不会转移到这个应用。临时签名重建后要复核系统授权。
- 测试包仅验证基础能力。WebKit 需要沙盒网络客户端权限，Rust 端禁用了远程翻译和图片服务。文件访问、麦克风和内购需要单独验证。

## 商店版的英文界面

- 在「设置 → 通用 → 界面语言」选择跟随系统（默认）、简体中文或 English。切换立即生效，偏好保存在本机。跟随系统时，macOS 首选语言为中文则显示简体中文，其余语言回退到英文。商店版网页视图通过 src/locale.ts 选择语言。原生菜单和错误提示由 src-tauri/src/locale.rs 选择。官网版不引入商店翻译插件。
- 静态页面文案在 scripts/i18n/html.json，动态文案在 ts.json 和 extra.json，私有窗口在 pro/web/en.ts。可用 `node scripts/i18n/extract.mjs index.html src/main.ts` 提取源文。翻译只匹配源码中的文案，保留 `${0}` 等插值编号。不要将协议值、样本、日志或用户输入当文案。改词典后重启 Vite。
- `make test-web` 包含翻译占位符、用户文本、静态页面、隐私和商品状态回归。

## 窗口键盘自检

面板、晾衣绳、划词卡片、贴图在 macOS 上都是不激活应用的浮动窗口，它们之间换键盘时系统常常不发失焦。这类问题（面板留在屏上却没有键盘，Esc、点外面都收不掉）只在真实的窗口系统里出现，单元测试测不到。改了这些窗口的显示、隐藏、拿键盘的代码后，跑一遍自检：

```sh
XPASTE_FOCUS_CHECK=/tmp/focus-go make dev-isolated   # 需要带私有组件（没有晾衣绳时不启动自检）
touch /tmp/focus-go                                  # 应用就绪后执行；约 25 秒，期间不要碰键盘鼠标
grep FOCUS .xpaste-dev/logs/xPaste.log | tail -12    # 最后一行：FOCUS 完成：N 项，失败 M 项
```

场景在 `src-tauri/src/focus_check.rs`，只编进开发构建。它从后端入口驱动，和真实鼠标点击不完全一样，通过后仍要手动点一遍。

## 排查长截图

开发构建里设 `XPASTE_LONG_DUMP=<目录> make dev-isolated`，长截图时每一帧按序号存成 PNG（正式构建不存）；用 `cargo run -p xpaste-core --example stitch_replay -- <目录> [--scale 2] [--out x.png]` 离线重放拼接，输出没接上的帧数、长图高度和最慢一帧的耗时，`--out` 把长图存成文件。存下的帧含屏幕内容，别提交进仓库。

## 目录结构

| 目录 | 内容 |
|---|---|
| `crates/xpaste-core` | 核心逻辑：类型识别、采集规则、SQLite 存储与搜索、拼音索引。不依赖 Tauri |
| `crates/xpaste-platform` | macOS / Windows 系统接口：剪切板、模拟粘贴、文字识别、视频元数据 |
| `src-tauri` | Tauri 应用层：把核心和平台接起来，管理面板窗口、托盘、快捷键、后台任务 |
| `src` | 面板前端（TypeScript + Vite，无框架），`src/api/` 是唯一调用 Tauri 的目录 |
| `scripts/site-demo/` | 使用真实应用前端和模拟数据生成演示 |
| `docs` | 功能规格说明、技术选型、设计文档（`specs/`）、实施计划（`plans/`）、验收记录 |

改行为之前先看 [功能规格说明](docs/xPaste-功能规格说明.md)，代码注释里的 “M05 规则 11” 这类编号都指向它。

两条硬约束：

- **日志里不能出现剪切板内容、标题、文件路径和搜索词。**
- **数据只存在本机。** 不加联网、同步或统计功能。例外只有三处：用户手动触发的翻译（M26），只发送要翻译的那段文字；检查更新（M28），请求地址里只有应用名、平台和版本号，另有标准 HTTP 请求头（更新组件自带的 User-Agent、Accept 等），不带授权码、设备标识和任何内容；xPaste Pro 的授权请求（`src-tauri/src/license.rs`），只发送授权码、设备哈希、电脑名和应用版本，没有授权码的用户不发任何请求。三处都不带剪切板内容。

## 分支与协作

采用 GitHub flow：

- `main` 是唯一的长期分支，随时可发布。它受保护，不能直接推送。
- 每个改动从 `main` 拉一个短分支（如 `feat/pinyin-search`、`fix/windows-ci`），推上去后开 Pull Request 到 `main`。外部贡献者先 fork 仓库再开 PR。
- PR 上的 CI 在 macOS 与 Windows 上各跑一遍 `make check`，两项都通过才能合并。发布版的完整编译（LTO，较慢）只在合并进 `main` 后由 `make release` 做；怀疑改动只影响发布版时，本地先跑 `make build-check`。合并后删掉分支。

## 发版

`.github/workflows/release.yml` 在推送 `v*` 标签时打 Apple 芯片、Intel、Windows 三个安装包，并发布 GitHub Release。每个安装包另存一份不带版本号的文件名（`xPaste_aarch64.dmg`、`xPaste_x64.dmg`、`xPaste_x64-setup.exe`），官网和 README 用 `releases/latest/download/<文件名>` 固定链接到最新版。

1. 同步改 `package.json` 与根 `Cargo.toml` 中 `[workspace.package]` 的版本号（`pnpm check:version` 检查两者一致），走 PR 合并到 `main`。
2. 先给私有组件仓库打同名标签并推送（`v0.2.1`），指向这次要带的那份私有代码。发版流程按标签拉私有代码，找不到同名标签就失败。
3. 在 `main` 上打附注标签并推送：`git tag -a v0.2.1 -m "<更新说明>" && git push origin v0.2.1`。标签必须等于 `v` + 版本号，不一致时流程直接失败。附注就是应用内更新显示的更新说明，进 `update-manifest.json`；打成轻量标签时说明为空，到 Issuance 后台再填。
4. 给已有标签补发或重发：Actions → Release → Run workflow，“Use workflow from”保持 `main`，填标签名。流程用 `main` 上的这份，代码仍是两边同名标签上的；选标签会用那个标签上的旧流程，没有 `release` Environment 的旧标签拿不到签名用的 Secrets。
5. 发布后把清单和带版本号的文件下载下来：`gh release download v<版本> -R Cocoon-break/xpaste -p 'update-manifest.json' -p 'xPaste_<版本>_*'`，到 Issuance 后台上传、发布，已装的应用才会收到这次更新。

**应用内更新**：正式版标签打出的安装包带应用内更新（规格说明 M28 规则 7），流程额外产出两个 macOS 更新包（`xPaste_<版本>_aarch64.app.tar.gz`、`xPaste_<版本>_x64.app.tar.gz`；Windows 直接用安装程序），用更新密钥签名；两个 dmg 不是更新包也要签（Issuance 发布时对每个文件验签），签名带版本号。签名都写进 Release 上的 `update-manifest.json`（更新包在 `assets`，dmg 在 `files[].signature`），`.sig` 文件不上传。清单里只有两个 dmg 带官网固定下载名；Windows 安装程序没有，官网的 Windows 下载照旧指向 GitHub，等安装程序有了代码签名再说。本地 `make release` 和源码构建不带这份配置（`src-tauri/tauri.updater.conf.json`，只在 `XPASTE_UPDATER=1` 时合并），不需要密钥。

- 首次：维护者执行 `pnpm tauri signer generate -w ~/.tauri/xpaste-updater.key` 生成更新密钥，把 `.pub` 的全文换掉 `src-tauri/tauri.updater.conf.json` 里的占位标记 `XPASTE-UPDATER-PUBKEY`；私钥全文和密码分别存进 Secrets `TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。
- 把签名相关的 Secrets 放进 GitHub Environment `release`（Settings → Environments；`release.yml` 的 build 任务已经指定它），按下面设置，再删掉仓库级的同名 Secrets，这样只有批准过的发版能拿到私钥。这是仓库设置，由维护者配置；没配之前用的是仓库级 Secrets。
  - Deployment branches and tags：选 Selected branches and tags，加标签规则 `v*` 和分支 `main`（补发从 `main` 运行，见第 4 步），其他分支和标签拿不到这个 Environment。
  - Required reviewers：设维护者（公开仓库免费可用）。
  - Environment secrets：`TAURI_SIGNING_PRIVATE_KEY`、`TAURI_SIGNING_PRIVATE_KEY_PASSWORD`、`APPLE_*` 六个、`PRO_DEPLOY_KEY`。`TAP_DEPLOY_KEY` 只给 tap 任务，那个任务没指定 Environment，留在仓库级。
- 更新密钥在 `make release` 所在的环境里：Tauri 打包时直接签名，所以构建代码能碰到私钥（已接受的残余风险）。想去掉这一点，可以不让打包器签名，改成构建完在单独一步给 `.app.tar.gz` 和安装程序签名，那一步才用私钥。
- 发布前 CI 会用 dmg 的签名核对 `tauri.updater.conf.json` 里的公钥（`scripts/release/verify-signature.js`）；私钥和公钥不是一对时发版失败。
- 撤回不是安全修复：被入侵的服务器可以把已撤回但签名有效的旧版本重放给旧客户端。因安全问题撤回时，一定要另发一个更新的修复版本。
- 更新窗口里显示的更新说明是不带签名的纯文本，被入侵的服务器可以改它（已接受的残余风险）。
- 工作流里的第三方 Action 都按完整 commit SHA 固定（行尾注释写版本）；升级时用 `git ls-remote https://github.com/<owner>/<repo> refs/tags/<标签>` 查新 SHA（附注标签看 `^{}` 那一行）。
- 私钥**另外离线备份**：丢了它，已装的应用再也收不到更新，只能让用户手动重装。
- 正式版缺私钥、公钥还是占位标记、或仓库变量 `XPASTE_SITE` 不是 `https://` 开头时，`release.yml` 会停下并说明原因。

**内测版**：标签在 `v` + 版本号后面带后缀（如 `v0.8.0-beta.1`），可以打在还没合并的分支上，私有组件仓库同样先打同名标签。

- 流程照样打三个安装包，只建草稿预发布：只有仓库成员看得到，不算最新版。
- 官网下载链接、应用里的检查更新、Homebrew tap 都不受影响。
- 安装包从草稿页下载，再自己发给内测的人。
- 给 Environment `release` 设了必须批准之后，内测标签的构建也要等批准，macOS 和 Windows 两个构建各批一次。

发布之后，流程里的 `tap` 任务会更新 [Cocoon-break/homebrew-tap](https://github.com/Cocoon-break/homebrew-tap) 里 `Casks/xpaste.rb` 的版本号和两个 dmg 的 sha256，用户 `brew upgrade --cask xpaste` 就能升到新版。

- 它用的是 tap 仓库上一把有写权限的 deploy key，私钥存在本仓库的 Secret `TAP_DEPLOY_KEY`。没配置时只发警告，不影响发布。
- 只在这次发布的就是最新版时更新；给旧标签补发不会把 tap 退回旧版本。
- cask 里的其他内容（最低系统版本、卸载时删除的数据目录等）在 tap 仓库里手动改，`tap` 任务只动 `version` 和 `sha256` 三处。

## Pro 代码

官方安装包带一个收费功能“晾衣绳便签”（xPaste Pro）。它的代码在私有仓库 `Cocoon-break/xpaste-pro`，克隆到本仓库的 `pro/` 目录（已被 `.gitignore` 忽略，不要 `git add pro`，在 `pro/` 里用它自己的 git）。

- **没有 `pro/` 目录时编译的是空实现**：功能不存在，设置里也没有“Pro”标签。`make check` 带不带 `pro/` 都要能过。
- 刚克隆出 `pro/` 后如果编译结果仍是空实现（`cfg(pro)` 没有切过来），执行 `touch crates/xpaste-pro/build.rs` 再编译。
- `crates/xpaste-pro/Cargo.toml` 的依赖要和私有实现 `pro/rust/` 用到的一致，私有实现多用了依赖时两边一起改。
- **公开代码与公开提交信息不写私有规格的编号**，注释里直接写规则本身。
- **授权由在线授权服务签发和管理**，本仓库里没有签发工具。应用端分两层：
  - `crates/xpaste-pro`（私有实现在 `pro/rust/`）不做网络，只规整授权码、算本机设备哈希、离线验证并保存授权服务发来的设备凭证、判断该不该续期。
  - `src-tauri/src/license.rs` 做网络：激活、每天静默续期、解绑设备、在本机停用，以及 `xpaste://activate?code=…` 链接。
- **按大版本收费**：买断授权的凭证里写明适用的大版本，应用的大版本 0.x 按 1 算，凭证的大版本要大于等于应用的；订阅不看大版本。发 2.0 之前，先定好升级价和给老用户的提示；不要为了“兼容”放宽判断，否则旧授权会在 2.0 上继续有效。
- **吊销、退款、解绑设备**都在授权服务的管理后台做。应用最晚第二天续期时得知；一直不联网的设备最长用到凭证过期。
- **站点地址 `XPASTE_SITE`**（如 `https://xpaste.example.com`，不带末尾斜杠）在编译时写进程序：授权接口是 `$XPASTE_SITE/v1/…`，购买页是 `$XPASTE_SITE/buy.html`。没设时不显示购买入口，激活报“授权服务还没开通”。开发构建（debug）里运行时的同名环境变量优先于编译时的。
- **验凭证的公钥**是 `pro/rust/license.rs` 里的常量 `PUBLIC_KEY`（授权服务管理后台“应用”页里 xpaste 的公钥）。开发构建里环境变量 `XPASTE_LICENSE_PUBKEY`（标准 base64）可以临时换一把；发布构建只认常量。
- **对着本机的授权服务联调**：
  - 运行应用：`XPASTE_SITE=http://localhost:18080 XPASTE_LICENSE_PUBKEY=<联调环境的公钥> make dev-isolated`。本机地址不走系统代理。开发版在 macOS 上注册不了 `xpaste://` 协议，激活链接要用安装包验。
  - 端到端检查（默认不跑，CI 不依赖它）：下单、模拟付款、激活、设备满员、解绑、续期、停用、吊销后续期被拒，用的是应用里的同一套代码。要授权服务开着 mock 收款渠道、有一个在售的买断商品 `pro-1x`（2 台设备）：

    ```sh
    XPASTE_SITE=http://localhost:18080 \
    XPASTE_LICENSE_PUBKEY=<联调环境的公钥> \
    XPASTE_E2E_INTERNAL=http://localhost:18081 \
    XPASTE_E2E_SITE_SECRET=<站点密钥> \
    XPASTE_E2E_ADMIN=<管理员用户名>:<密码> \
    cargo test -p xpaste --lib e2e_against_local_issuance -- --ignored --nocapture
    ```
- **签名团队校验**：macOS 正式构建（release）只有用团队 `GP6QC26B5F` 的 Developer ID 证书签名时才启用 Pro，没签名、ad-hoc 签名或别的证书重签的副本表现同开源版（没有晾衣绳和“Pro”标签）。开发构建（`make dev-isolated`）不查。本地打测试用的 Pro 安装包要带上签名身份：`APPLE_SIGNING_IDENTITY="Developer ID Application: …（GP6QC26B5F）" pnpm tauri build --bundles dmg`（不设 `APPLE_ID` 等就只签名不公证）。Windows 安装包没签名，不做这项校验。
- **“打开方式”的登记**：带 `pro/` 时 `make release` 打的安装包在系统的“打开方式”里登记 xPaste（改字，备选，不改默认应用）。直接跑 `pnpm tauri build` 不登记：macOS 的文件关联在 `src-tauri/tauri.macos.pro.conf.json`，Windows 由 `src-tauri/windows/hooks.nsh` 按环境变量 `XPASTE_PRO` 写注册表，两样都由 Makefile 带上。
- 维护者须知：删掉数据目录里的 `pro.json` 会重新开始 14 天试用，测试试用与到期时可以用它。
- **发版前**：在公开仓库的 Settings → Secrets and variables → Actions → Variables 里设好 `XPASTE_SITE`；把 `pro/rust/license.rs` 的 `PUBLIC_KEY` 换成正式授权服务的公钥，并删掉它上面的 `LOCAL-E2E-KEY` 标记。正式版标签（不带 `-`）缺任何一项，`release.yml` 都会停下并说明原因；内测标签不拦。
- **发版**：`release.yml` 用 Secret `PRO_DEPLOY_KEY`（`xpaste-pro` 仓库的只读 deploy key）拉取 `pro/`，所以官方安装包带 Pro；没配置时拉取失败，发版会直接停下。流程还会检查安装包的 Rust 一侧带上了 Pro：在二进制里查找标记字符串 `pro.json.tmp`（出自 `pro/rust/trial.rs`）。改了那个文件名要两处同步。

## 官网与本地演示

官网、购买流程、站点测试和部署由独立的 `sites` 仓库维护。构建应用无需检出站点仓库。

- 面板、划词卡片和截图遮罩共用应用前端，演示数据和接口替身在 `scripts/site-demo/`。改动后运行 `make site-demo`，在 `target/site-demo/` 中查看三个页面或用 `scripts/guide-shots.py` 生成使用说明配图。
- 演示产物不提交到应用仓库。维护者在相邻的站点仓库运行 `pnpm --filter @sites/xpaste sync-demo`，检查后在站点仓库提交。
- 商店版的离线隐私与联系说明来自 `src/mas-privacy.json`。维护者从站点的中英文页面同步正文，应用运行时无需加载网页。

## 在 macOS 上打 Windows 安装包

`tauri build` 只给当前系统打包，所以 Mac 上默认只有 `.dmg`。装好下面的工具后，`make release-win`（或 `make release`）会用 Tauri 的交叉编译把 Windows 安装程序也打出来，和其他安装包一起放到 `target/installers/`（原始位置 `target/x86_64-pc-windows-msvc/release/bundle/nsis/`）：

```sh
rustup target add x86_64-pc-windows-msvc
brew install nsis llvm lld     # makensis、clang-cl / llvm-rc、lld-link
cargo install cargo-xwin        # MSVC 运行库与 Windows SDK（首次运行下载约 1.5 GB 到 ~/.cache/cargo-xwin）
```

这是 Tauri 标为实验性的路径：产物没有在 Windows 上签名，WebView2 引导下载和安装脚本的行为还要在真实 Windows 上验证一次。正式发布用的是 CI 的 Windows 机器打出来的包。

## 签名与公证

- **macOS**：安装包用 Developer ID Application 证书签名并公证。
  - CI：`release.yml` 把仓库 Secrets 里的六个值传给 `make release`，Tauri 签名并公证 `.app`；之后再把 dmg 本身提交公证、附上票据（Tauri 只公证 `.app`）。最后检查 dmg 和里面的 `.app` 都带公证票据、系统放行，`.app` 的签名团队和 `pro/rust/genuine.rs` 里的团队号一致，否则失败，不发布。
    - `APPLE_CERTIFICATE`：证书连同私钥导出的 `.p12`，base64 编码
    - `APPLE_CERTIFICATE_PASSWORD`：`.p12` 的导出密码
    - `APPLE_SIGNING_IDENTITY`：证书名称，如 `Developer ID Application: <名字> (<TEAM ID>)`
    - `APPLE_ID`：Apple 账号
    - `APPLE_PASSWORD`：App 专用密码（在 account.apple.com 生成，不是账号密码）
    - `APPLE_TEAM_ID`：团队 ID
  - 本地：钥匙串里装好证书，设置后四个环境变量再运行 `make release`。不设置时打出来的是未签名包。本地只公证 `.app`，dmg 本身没有公证；正式发布以 CI 打出的包为准。
  - 签名后开启 Hardened Runtime，录屏的麦克风靠 `src-tauri/Entitlements.plist` 里的 `com.apple.security.device.audio-input`；以后用到摄像头、Apple 事件之类受限能力时在这里加对应的项。
- **Windows**：还没有签名，拿到证书后：
  1. 把代码签名证书导入“当前用户 → 个人”证书存储。
  2. 在 `src-tauri/tauri.windows.conf.json` 的 `bundle.windows` 下加三项：`certificateThumbprint`（证书指纹）、`digestAlgorithm: "sha256"`、`timestampUrl`（证书颁发机构提供的时间戳服务地址）。
  3. 运行 `make release`。

## 提交前的公开范围检查

本仓库只接收可公开的代码与文档。首次检出后在根目录运行 `python3 scripts/public_check.py install`。该命令为本地仓库安装暂存区、提交说明和推送历史检查，不会覆盖其他钩子。已有自定义钩子时，在对应钩子中调用 `python3 scripts/public_check.py <钩子名> "$@"`，推送钩子还需传入原始标准输入。

提交前按 [公开仓库提交约定](AGENTS.md) 检查差异与作者信息。命中规则时先在本机检查对应提交，不要把原文复制进公开日志或问题单。规则只覆盖常见路径和文字特征，截图、二进制内容及业务细节仍需人工复核。PR 检查是补充措施，推送到公开分支后内容已经公开。
