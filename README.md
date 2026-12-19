# my-memory（Tauri 2 重构版）

本地定时提醒系统，使用 **Tauri 2 + Rust + 原生 TypeScript/Vite** 重构原 Fyne/Go 版本。

## 版本

```
package.json /Cargo.toml / tauri.conf.json 建议打包前版本号保持一致

V=1.0.3 && sed -i '' -E "s/\"version\": \"[^\"]+\"/\"version\": \"$V\"/" package.json src-tauri/tauri.conf.json && sed -i '' -E "s/^version = \".*\"/version = \"$V\"/" src-tauri/Cargo.toml && (cd src-tauri && cargo build)

```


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
| macOS | `~/Library/Application Support/my-memory` |
| Linux | `~/.config/my-memory`（遵循 `XDG_CONFIG_HOME`） |
| Windows | `%APPDATA%\my-memory` |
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
