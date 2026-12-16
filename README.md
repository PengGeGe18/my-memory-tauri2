# my-memory（Tauri 2 重构版）

本地定时提醒系统，使用 **Tauri 2 + Rust + 原生 TypeScript/Vite** 重构原 Fyne/Go 版本。

## 功能

- 周期提醒：工作日、单休、大小周、年/月/周/日/小时/分钟，支持周期倍数
- 法定节假日：从苹果 iCloud 同步 `cn_zh.ics`，工作日类周期自动跳过休息日、调休上班日照常提醒
- 额外提醒：同一次提醒内可按 1 分钟 / 5 分钟 / 10 分钟 / 30 分钟 / 小时重复
- 通知渠道：Webhook（钉钉 / 企业微信 / 飞书 / 通用 JSON）→ 系统通知 → 控制台降级
- 通知记录：每个提醒最多保留 50 条，列表默认展示最新 5 条，可展开全部
- Webhook 列表：独立的可复用通知地址管理，可测试发送
- 预览：未来 1 周 / 1 月 / 3 月 / 6 月日历，标记节假日与调休
- 提醒拖动排序、导入导出 JSON 备份、中英文切换
- 桌面端：关闭窗口隐藏到系统托盘，托盘菜单可打开窗口或退出

数据文件（`plans.json` / `reminders.jsonl` / `holidays.json` / `settings.json`）与原 Go 版**完全兼容**，默认目录：

| 平台 | 路径 |
| --- | --- |
| macOS | `~/Library/Application Support/local-reminder` |
| Linux | `~/.config/local-reminder`（遵循 `XDG_CONFIG_HOME`） |
| Windows | `%APPDATA%\local-reminder` |
| Android | 应用私有配置目录 |

可通过环境变量 `REMINDER_DATA_DIR` 指定其他目录。

---

## 一、环境要求（详细）

### 1. 通用依赖

| 依赖 | 版本要求 | 说明 |
| --- | --- | --- |
| Rust | ≥ 1.77.2（建议 stable） | Tauri 后端编译，使用 rustup 管理 |
| Cargo | 随 rustup 安装 | Rust 包管理 |
| Node.js | ≥ 18（建议 20 LTS） | 前端构建 |
| npm | ≥ 8 | 安装前端依赖与 Tauri CLI |
| Tauri CLI v2 | `@tauri-apps/cli@^2` | 已写入 devDependencies，`npm install` 后可用 `npm run tauri` |

### 2. macOS

```bash
# 1) Xcode 命令行工具（提供 clang、codesign、hdiutil）
xcode-select --install

# 2) Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustc --version   # 应 >= 1.77.2

# 3) 需要构建 Intel + Apple Silicon 通用包时
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

> 提示：如果所在环境不允许 `curl | sh`，可先下载官方 [rustup-init](https://rustup.rs/) 校验后执行，或使用 `brew install rustup-init && rustup-init`。

### 3. Windows

1. 安装 **Visual Studio Build Tools**，勾选「使用 C++ 的桌面开发」（MSVC v143 + Windows 10/11 SDK）
2. 安装 **WebView2 Runtime**（Windows 10/11 通常已自带）
3. 安装 [rustup](https://rustup.rs/)：`rustup default stable`
4. 安装 Node.js 20 LTS
5. 打包 MSI 由 Tauri 自动下载 WiX，无需手动安装

### 4. Linux（Ubuntu / Debian）

```bash
sudo apt-get update
sudo apt-get install -y \
  libwebkit2gtk-4.1-dev \
  libgtk-3-dev \
  libayatana-appindicator3-dev \
  libappindicator3-dev \
  librsvg2-dev \
  libxdo-dev \
  libssl-dev \
  build-essential \
  curl wget file patchelf
```

- Ubuntu 22.04 / 24.04 均可使用 `libwebkit2gtk-4.1-dev`
- 系统通知依赖桌面环境的通知服务（如 `notify-send` / libnotify），缺失时自动降级为控制台输出
- 托盘依赖 AppIndicator（`libayatana-appindicator3-dev`）

### 5. Android（可选）

| 依赖 | 版本 | 说明 |
| --- | --- | --- |
| JDK | 17 | Android Gradle 构建 |
| Android SDK | `platforms;android-34`、`build-tools;34.0.0` | 通过 Android Studio 或 sdkmanager 安装 |
| Android NDK | `26.1.10909125` | 与 CI 保持一致 |
| Rust 目标 | `aarch64-linux-android`、`armv7-linux-androideabi`、`i686-linux-android`、`x86_64-linux-android` | `rustup target add ...` |

环境变量：

```bash
export ANDROID_HOME="$HOME/Library/Android/sdk"      # macOS 示例
export NDK_HOME="$ANDROID_HOME/ndk/26.1.10909125"
export PATH="$NDK_HOME:$PATH"
```

常用命令：

```bash
npm run tauri android init        # 生成 src-tauri/gen/android
npm run tauri android dev         # 连接设备/模拟器调试
npm run tauri android build --apk # 生成 APK
```

> 移动端说明：系统托盘、关闭隐藏窗口仅桌面端生效；文件导入导出走系统文件选择器（Android 使用 SAF），如设备不支持会返回错误提示。

---

## 二、本地开发与构建

```bash
npm install          # 安装前端依赖（含 Tauri CLI）
npm run tauri dev    # 开发模式（Vite + Tauri 热更新）
npm run tauri build  # 生产构建，产物在 src-tauri/target/release/bundle
```

单独检查：

```bash
npx tsc --noEmit                 # 前端类型检查
cargo test --manifest-path src-tauri/Cargo.toml   # Rust 单元测试（周期计算 / ICS 解析）
```

生成图标（修改 `app-icon.png` 后执行）：

```bash
npm run tauri icon app-icon.png
```

---

## 三、目录结构

```
.
├── index.html
├── src/                     # 原生 TypeScript 前端
│   ├── app.ts               # 路由、侧边栏、事件监听
│   ├── api.ts               # invoke 封装
│   ├── i18n.ts              # 中英文文案与周期定义
│   ├── pages/               # 提醒列表 / 新增 / 预览 / Webhook / 设置
│   └── style.css            # macOS 风格样式（自适应窗口）
├── src-tauri/
│   ├── src/
│   │   ├── model.rs         # 数据结构（与旧版 JSON 兼容）
│   │   ├── store.rs         # 文件存储、原子写、文件锁、日志保留
│   │   ├── schedule.rs      # 周期推进、工作日/大小周、预览
│   │   ├── holiday.rs       # ICS 解析与同步
│   │   ├── webhook.rs       # 钉钉/企微/飞书/通用推送
│   │   ├── engine.rs        # 每秒调度、错过跳过、通知分发
│   │   ├── commands.rs      # 前端命令
│   │   └── lib.rs           # 应用启动、托盘、关闭隐藏
│   ├── capabilities/        # 权限配置
│   └── tauri.conf.json
├── .github/workflows/       # ci.yml / release.yml
└── app-icon.png             # 图标源文件（1024×1024 推荐）
```

---

## 四、GitHub Actions

参考 LibreTV-App 的自动化结构，拆分为两个工作流：

### `ci.yml`

- 触发：`push`（main/master、`v*` 标签）与 Pull Request
- **desktop**：`macos-latest` / `ubuntu-22.04` / `windows-latest` 矩阵构建，上传 dmg、AppImage、deb、msi、exe 等产物
- **android**：Ubuntu 22.04 上安装 JDK 17、SDK 34、NDK 26.1，运行 `tauri android init --ci` 后构建 APK

### `release.yml`

- 触发：推送 `v*` 标签（如 `v0.1.0`）
- 自动把标签版本号写入 `tauri.conf.json` 与 `Cargo.toml`
- 构建 macOS Universal（ARM64 + x64，`--target universal-apple-darwin`）/ Linux x64 / Windows x64 与 Android，最后用 `softprops/action-gh-release` 发布 Release

可选 Secrets（Android 签名）：

| Secret | 用途 |
| --- | --- |
| `ANDROID_SIGNING_KEY_JKS_BASE64` | keystore 的 base64 文本 |
| `ANDROID_KEYSTORE_PASSWORD` | keystore 密码 |
| `ANDROID_KEY_ALIAS` | 密钥别名 |
| `ANDROID_KEY_PASSWORD` | 密钥密码 |

未配置时生成未签名 APK。

---

## 五、行为说明

- **通知优先级**：配置了 Webhook 时只发 Webhook；未配置时调用系统通知，失败则写入控制台日志
- **错过提醒**：应用启动时，早于当前时间 60 秒以上的历史提醒标记为「已跳过」，不会集中补发
- **日志保留**：每个提醒仅保留最新 50 条通知记录，按触发时间倒序展示
- **节假日更新**：启动后同步一次，之后每 12 小时刷新；同步成功会顺延落在休息日的主提醒
- **首次启动**：macOS / Android 需在系统弹窗中允许通知
