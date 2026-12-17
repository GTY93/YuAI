> 发布签名和在线更新以 [UPDATE.md](UPDATE.md) 为准。

# YuAI 构建与开发说明

本文档说明如何在本地开发、测试并构建 YuAI 的 Windows 安装包，以及 CI 的行为与签名状态。

---

## 1. 目标平台与前置条件

| 项目 | 要求 |
| --- | --- |
| 构建 Windows 安装包的宿主系统 | Windows 10 / 11 x64（Tauri 的 NSIS 打包器只能在 Windows 上运行） |
| Node.js | 22 LTS（含 npm），`node -v` ≥ 22 |
| Rust | stable 工具链，Windows 上使用 `x86_64-pc-windows-msvc`（`rustup default stable-msvc` 或安装 rustup 默认配置） |
| C++ 构建工具 | Visual Studio 2022 Build Tools，勾选「使用 C++ 的桌面开发」与 Windows 10/11 SDK |
| WebView2 | Windows 11 已内置；Windows 10 若缺失，安装包会静默运行微软的 WebView2 Bootstrapper 进行安装（`webviewInstallMode: embedBootstrapper`） |
| Tauri CLI | 已作为 devDependency 安装（`@tauri-apps/cli` 2.x），无需全局安装 |

> Linux 上可以开发前端、运行全部 Rust 测试，并构建 Linux 调试版二进制（见第 6 节），但**不能**生成 NSIS 安装包。Windows 安装包请在 Windows 或 GitHub Actions 的 `windows-latest` 上构建。

---

## 2. 安装依赖

```powershell
# 在仓库根目录执行
npm ci
```

- `npm ci` 严格按照 `package-lock.json` 安装，不会改动锁文件。
- Rust 依赖由根目录的 `Cargo.lock` 锁定，首次 `cargo build` / `npm run tauri build` 时自动拉取。
- 如果所在网络无法访问默认 npm 源，可临时指定：`npm ci --registry=https://registry.npmjs.org`。

---

## 3. 开发模式

```powershell
# 启动完整桌面客户端（Vite 开发服务器 + Tauri 窗口）
npm run tauri dev

# 只预览界面（浏览器打开 http://localhost:1420）
npm run dev
```

- `npm run dev` 在浏览器中运行时，前端会启用**仅开发模式存在**的内存模拟后端 `src/lib/mock.ts`（预置服务商、示例会话、流式模拟、备份恢复模拟等），不会发起任何真实网络请求。该模块通过 `import.meta.env.DEV` 判断，生产构建会被完全剔除。
- `npm run tauri dev` 使用真实的 Rust 后端与真实网络；此时界面中看到的是你自己的数据。
- Vite 固定端口 `1420`（`strictPort`）。若端口被占用，请先结束占用进程。

---

## 4. 测试与静态检查

```bash
npm run typecheck      # vue-tsc --noEmit
npm test               # vitest run（Markdown 安全边界、用量与格式化）
npm run build          # 类型检查 + vite 生产构建

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- 所有 Rust 测试（包括 `crates/yuai-core/tests/gateway_mock.rs` 中的 HTTP 联调）都使用 `127.0.0.1` 上的本地模拟服务，**不需要任何真实 API Key**，也不会访问外网或产生费用。
- 前端测试在 jsdom 中运行，同样不访问网络。

---

## 5. 构建 Windows 安装包

```powershell
npm run tauri build
```

该命令会依次执行：

1. `beforeBuildCommand`：`npm run build`（`vue-tsc --noEmit && vite build`），产物输出到 `dist/`；
2. `cargo build --release` 编译 `src-tauri`（启用 `custom-protocol`，前端资源内嵌进可执行文件，不启动本地 HTTP 服务）；
3. 调用 NSIS 生成安装包。

产物位置：

```
target/release/yuai.exe
target/release/bundle/nsis/YuAI_1.0.0-alpha.2_x64-setup.exe
```

生成校验和（PowerShell）：

```powershell
Get-FileHash -Algorithm SHA256 target/release/bundle/nsis/YuAI_1.0.0-alpha.2_x64-setup.exe
```

### NSIS 配置摘要（`src-tauri/tauri.conf.json`）

| 配置 | 值 | 说明 |
| --- | --- | --- |
| `bundle.targets` | `["nsis"]` | 仅生成 NSIS 安装包 |
| `windows.nsis.installMode` | `currentUser` | 按当前用户安装到 `%LOCALAPPDATA%\YuAI`，无需管理员权限 |
| `windows.nsis.languages` | `["SimpChinese"]` | 简体中文安装界面 |
| `windows.nsis.installerIcon` | `icons/icon.ico` | 由 `YuAI.ico` 转换得到的安装器图标 |
| `windows.nsis.compression` | `lzma` | 压缩安装包体积 |
| `windows.webviewInstallMode` | `embedBootstrapper`（`silent: true`） | 缺少 WebView2 时静默安装运行时 |

### 升级与卸载行为

- **升级**：直接运行新版本安装包覆盖安装。安装器只替换程序文件，不会触碰 `%APPDATA%\ai.yujian.yuai\` 下的 `yuai.sqlite3`，因此会话、草稿、用量与设置都会保留。
- **卸载**：卸载程序会移除安装目录、开始菜单与快捷方式，但**不会删除** `%APPDATA%\ai.yujian.yuai\` 中的聊天记录（便于重新安装后继续使用）。如需彻底清除，请先在「设置 → 数据与隐私」中清空数据并删除服务商凭据，或手动删除该目录。
- 安装包不会写入或携带任何用户数据与密钥。

### 代码签名状态

**当前安装包未进行代码签名。**「设置 → 关于」页面会如实显示：

> 未签名（开发构建，安装包未进行代码签名）

未签名的影响：首次运行可能出现 Windows SmartScreen 警告，需要点击「更多信息 → 仍要运行」。正式发布前建议使用受信任的代码签名证书签名（Tauri 2 支持在 `bundle.windows` 中配置证书指纹或自定义签名命令），签名后请同步更新「关于」页中的 `SIGNATURE_STATUS` 文案。

---

## 6. 在 Linux 上开发与验证

Ubuntu 22.04 / Debian 12 等发行版需要安装 Tauri 2 的系统依赖：

```bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev librsvg2-dev patchelf \
  build-essential libssl-dev libxdo-dev
```

随后可以：

```bash
npm ci
npm run build                                   # 仅前端
cargo test --workspace                          # 全部 Rust 测试（含本地模拟服务联调）
cargo check -p yuai-core --target x86_64-pc-windows-gnu   # 校验 Windows 凭据管理器 / 注册表代码可编译
npm run tauri build -- --debug --no-bundle      # 构建 Linux 调试版二进制（不打包）
```

- Linux 调试版二进制位于 `target/debug/yuai`，前端资源已内嵌，可直接运行。
- Linux 上 Windows 凭据管理器不可用，`system_store()` 返回「不支持」实现：保存 API Key 会明确报错，不会降级为明文。因此 Linux 版本仅用于开发与界面走查，**不是交付目标**。
- 交叉编译到 Windows 仅用于 `cargo check` 级别验证；正式安装包请使用 Windows 构建。

---

## 7. 持续集成与发布

### `.github/workflows/ci.yml`

在推送到 `main` 与所有 Pull Request 时触发（也可手动触发）：

| 任务 | 运行环境 | 内容 |
| --- | --- | --- |
| `frontend` | `ubuntu-latest` | `npm ci` → `npm run typecheck` → `npm test` → `npm run build`，上传 `dist` 产物 |
| `rust` | `ubuntu-latest` | 安装 Tauri 系统依赖 → `cargo fmt --all -- --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace` |
| `windows-build` | `windows-latest` | `npm ci` → `npm run tauri build` → 生成 `SHA256SUMS.txt` → 上传 NSIS 安装包产物 |

CI 不需要任何仓库密钥（Secrets）或真实 API Key。

### `.github/workflows/release.yml`

**只在人工手动触发（workflow_dispatch）时运行**，不会在任何 push 时自动发布：

1. 必须输入与版本一致的标签（如 `v1.0.0-alpha.2`）并输入 `PUBLISH` 确认；
2. 校验当前提交存在已成功的 `CI` 运行记录，否则拒绝发布；
3. 校验同名 Release 与同名标签均不存在，**不会覆盖已有发布**；
4. 在 `windows-latest` 上重新构建安装包，生成 `SHA256SUMS.txt`，创建 Release 并附加安装包。

发布前请确认：

- `package.json`、`Cargo.toml`、`src-tauri/tauri.conf.json` 中的版本号一致；
- 已将「检查更新」默认地址 `update_endpoint` 中的占位仓库 `YuAI-Yujian/YuAI` 改为实际仓库；
- 已在 Windows 实机完成安装、升级、卸载与真实服务商联调（见 `TEST-REPORT.md` 的未验证项清单）。

---

## 8. 品牌素材与图标

| 文件 | 用途 |
| --- | --- |
| `src-tauri/icons/YuAI.ico` | 需求方提供的原始 Windows 图标（保留备查） |
| `src-tauri/icons/icon.ico`、`32x32.png`、`128x128.png`、`128x128@2x.png`、`256x256.png`、`512x512.png` 等 | 由 `YuAI.ico` / 深色底图生成的 Tauri 图标集 |
| `src/assets/brand/YuAI-transparent.png` | 需求方提供的透明底标识原图 |
| `src/assets/brand/yuai-mark.png`、`yuai-favicon.png` | 界面品牌区与 favicon 使用的裁剪版本 |
| `docs/YuAI-dark.png`、`docs/YuAI-tile.png` | 深色原图与 512px 深色底图标源文件 |

如需重新生成图标集（例如替换品牌素材后）：

```bash
npx tauri icon docs/YuAI-tile.png
```

该命令会覆盖 `src-tauri/icons/` 下的生成文件；执行后请确认 `tauri.conf.json` 中引用的图标文件仍存在，并保留 `YuAI.ico` 原始素材。

---

## 9. 常见问题

| 现象 | 处理 |
| --- | --- |
| `npm ci` 报网络或证书错误 | 检查代理；必要时加 `--registry=https://registry.npmjs.org` |
| PowerShell 提示「无法加载文件 npm.ps1，因为在此系统上禁止运行脚本」 | 改用 `npm.cmd`，或以管理员身份执行 `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` |
| `cargo` 找不到链接器 `link.exe` | 未安装 Visual Studio 2022 Build Tools 的 C++ 桌面开发组件，或未使用 MSVC 工具链 |
| `tauri dev` 提示端口 1420 被占用 | 关闭占用 1420 端口的进程后重试（Vite 配置为 `strictPort`） |
| 启动后提示缺少 WebView2 | 安装微软 WebView2 Runtime；使用安装包安装时会自动静默安装 |
| 运行安装包出现 SmartScreen 警告 | 当前安装包未签名，属预期现象；点击「更多信息 → 仍要运行」 |
| 设置里保存 API Key 提示凭据写入失败 | 仅出现在非 Windows 系统或系统凭据服务异常时；YuAI 不会把密钥降级保存为明文 |
| 恢复备份后所有服务商都提示未配置密钥 | 备份不包含密钥，属预期行为；请重新录入 API Key |
