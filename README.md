> alpha.3 新增功能及使用限制请见 [发布说明](RELEASE.md)。

# YuAI · 宇见智能

YuAI 是宇见智能的 **Windows 桌面 AI 对话客户端**：直连你自己配置的模型服务商（DeepSeek、OpenAI 或任意 OpenAI Chat Completions 兼容接口），聊天记录、草稿与用量全部保存在本机。不需要注册账号，不经过中转服务器，没有遥测与后台上传。

- 版本：`1.0.0-alpha.3`
- 技术栈：Tauri 2 · Vue 3 · TypeScript · Vite · Rust · SQLite
- 平台：Windows 10 / 11 x64（NSIS 安装包）；开发环境另可在 Linux 上构建与调试
- 界面语言：简体中文

---

## 目录

- [功能范围](#功能范围)
- [界面截图](#界面截图)
- [技术架构](#技术架构)
- [安全与隐私设计](#安全与隐私设计)
- [数据存储位置](#数据存储位置)
- [开发与构建](#开发与构建)
- [测试与验收](#测试与验收)
- [已知限制与未验证项](#已知限制与未验证项)
- [版本与变更](#版本与变更)

---

## 功能范围

### 服务商与模型

| 能力 | 说明 |
| --- | --- |
| 内置预设 | **DeepSeek**（默认 `https://api.deepseek.com`，不加 `/v1`）、**OpenAI**（默认 `https://api.openai.com/v1`）、**自定义接口**（保留你填写的任意路径前缀，例如 `https://gateway.example.com/openai/v1`） |
| 多份配置 | 每个服务商是一份独立配置：显示名称、Base URL、API Key、默认模型 ID，可同时保存多份并随时切换 |
| 路径规范化 | 自动去掉末尾多余的 `/`、`/chat/completions`、`/completions`、`/models`，不会拼出 `/v1/v1` 或重复的 `/chat/completions` |
| 模型列表 | 手动点击刷新，读取 `/models` 并去重排序；刷新失败不影响手动填写模型 ID |
| 连接测试 | 只请求模型列表（不消耗 Token），区分连接正常、鉴权失败、网络不可达、模型不在列表中 |
| 推理测试 | 发送一条极短的测试消息（`max_tokens` 上限 16），**会明确提示可能计费**，并且必须由你点击确认后才会发出 |
| 能力开关 | 高级参数里可控制是否发送 `stream_options.include_usage`、`temperature`、`max_tokens`，以及是否解析服务商返回的推理摘要 |
| 仅请求所选模型 | 发送时严格使用当前会话 / 顶部下拉选中的模型，不会静默替换成其它模型 |

### 对话

- 流式与非流式回复；流式解析按 SSE 事件边界处理，覆盖 UTF-8 字符跨分片、空 delta、注释行、`[DONE]`、`usage` 尾包、服务端提前断开。
- 发送按钮在生成期间变为**停止**；停止会取消网络任务、把已生成内容落盘并标记为「已停止」，之后到达的迟到事件全部丢弃。
- 每次发送绑定：请求 ID、会话 ID、配置 ID、模型快照、单价快照；切换会话不会串流。
- **重新生成**会新增一个版本并保留旧版本，可在 `‹ n / m ›` 之间切换；上下文只使用当前激活版本。
- 切换服务商且当前会话已有消息时，会询问「新建空白对话」还是「携带历史继续」。
- 多轮上下文按「设置 → 对话」中的轮数上限裁剪，裁剪只影响本次请求，不改动本地历史，并在回答下方提示已裁剪。
- 每个会话可单独设置系统提示词。
- 异常中断（进程退出、断网、流未正常结束）在下次启动时标记为「已中断」，保留已生成内容，需手动重试，**不会自动重复计费**。
- 错误分为：网络、证书、超时、密钥、余额、限流、模型不支持、上下文过长、服务端、配置等类别，并给出可执行的下一步提示；错误文案会脱敏，不包含密钥。
- Markdown 渲染：表格、公式（KaTeX）、代码高亮（highlight.js）；代码块带语言标签与复制按钮，长行横向滚动；不渲染原始 HTML；外链点击前确认并由系统浏览器打开；远程图片默认不加载（可在外观设置中允许，仅 `https://`）。
- 输入框固定在底部，圆角 16px，自动增高约 8 行后内部滚动；`Enter` 发送、`Shift+Enter` 换行；中文输入法组合输入与候选确认期间按回车不会发送。
- 向上滚动查看历史时停止自动滚动，并出现「回到底部」按钮；有新内容时显示未读圆点。
- 空对话页提供三个起点：「解释代码 / 润色文字 / 翻译成英文」，点击只把草稿填入输入框，不会自动发送。
- 快捷键：`Ctrl+N` 新建对话、`Ctrl+K` 聚焦搜索、`Esc` 关闭弹层。

### 外观与窗口

- 深海蓝 + 青绿配色；默认跟随系统，可手动切换浅色 / 深色。
- 默认窗口 1240×800，可自由缩放；最小 800×600。
- 左侧 248px 侧栏：品牌区、新建对话、本地搜索、置顶与按日期分组的历史、底部设置入口。
- 窗口宽度小于 960px 时侧栏收为抽屉；右侧顶部依次是侧栏开关、当前模型下拉、会话菜单。
- 正文字号 16px、行高 1.7、系统中文字体栈、内容最大宽度 820px。

### 网络

- 三种模式：直连、跟随系统代理、手动代理（HTTP / SOCKS5，支持用户名密码）。
- 代理密码与 API Key 一样存放在系统凭据管理器，不写入 SQLite。
- 代理不可用时直接报错，**不会静默回退到直连**。
- 只允许 HTTPS；仅当 Base URL 的主机是回环地址（`localhost` / `127.0.0.1` / `::1`）时允许 HTTP，便于对接本地模拟服务。
- 跨主机重定向一律拒绝（不携带 `Authorization` 跟随）；同一主机的重定向最多 5 次。

### 数据与隐私

- 本地 SQLite 保存：非敏感服务商配置、会话、消息与版本、草稿、用量、单价、设置。
- 中文子串搜索（标题与当前版本正文），支持重命名、置顶、删除、复制全部内容、单会话导出 Markdown。
- 删除会话会级联清理消息与版本；删除服务商只清除凭据与配置，历史对话仍可阅读。
- **备份**：用 `VACUUM INTO` 生成一致性快照（`.sqlite` 文件）；**恢复**前校验 SQLite 头、`integrity_check`、数据结构版本与必需的数据表，并自动把当前数据另存为 `yuai-pre-restore-<时间>.sqlite`。
- **用量统计**：按消息、会话、月份、模型汇总服务商实际返回的 Token；每个模型可设置输入 / 输出单价（每百万 Token，支持 CNY / USD），每次请求保存当时的单价快照；缺少用量显示「未提供」，缺少单价显示「无法估算」，绝不按 0 元计；不同币种分开汇总；界面注明「实际账单以服务商为准」。
- 不包含遥测、崩溃上报、远程标题生成（标题取首条消息）或任何后台上传。

### 关于与更新

- 支持手动检查更新并打开 GitHub 发布页，见 [配置说明](UPDATE.md)。
- 显示当前版本、安装包签名状态（当前为未签名开发构建）、更新检查范围与技术栈信息。

### 本版本不包含（已预留位置）

Claude / Gemini 原生协议、WebDAV / 云同步、iPhone 客户端、插件与 MCP、团队协作等。界面中不会为这些功能放置无作用的按钮。

---

## 界面截图

截图位于 [`docs/screenshots/`](docs/screenshots/)。除最后一张外，均为在 **Vite 开发服务器 + 无头 Chromium（Playwright，Linux）** 中渲染，并使用仅开发模式存在的内存模拟后端（`src/lib/mock.ts`）填充示例数据；生产构建不包含模拟后端。最后一张是 **Tauri 2 实际构建的 Linux 调试版二进制**在 Xvfb + WebKitGTK 中启动后的真实首屏。

| 文件 | 内容 |
| --- | --- |
| `01-main-dark.png` | 深色主题主界面：代码块、表格、公式、引用、被拦截的远程图片、用量标签 |
| `02-main-light.png` | 浅色主题主界面 |
| `03-greeting.png` | 已配置服务商、尚无消息时的问候语与三个起点 |
| `04-settings-providers.png` | 设置 → 服务商列表与连接状态 |
| `05-settings-provider-form.png` | 添加服务商表单（预设、Base URL、密钥可见性开关、连接测试 / 推理测试） |
| `06-settings-chat.png` | 设置 → 对话（上下文轮数、流式、推理摘要） |
| `07-settings-appearance.png` | 设置 → 外观（主题卡片、远程图片开关） |
| `08-settings-network.png` | 设置 → 网络（直连 / 系统 / HTTP / SOCKS5） |
| `09-settings-data.png` | 设置 → 数据与隐私（数据位置、备份、恢复、清空） |
| `10-settings-about.png` | 设置 → 关于（版本、签名状态、手动检查更新） |
| `11-usage.png` | 用量统计弹窗（本月 / 全部、按模型、按会话、按月份） |
| `12-long-code.png` | 超宽代码块在 820px 内容宽度内横向滚动（`scrollWidth 2625 / clientWidth 818`），并显示「回到底部」 |
| `13-narrow-820x620.png` | 窄窗口 820×620 下的可用布局 |
| `14-narrow-drawer.png` | 窄窗口下打开侧栏抽屉 |
| `15-connect-empty.png` | 未配置任何服务商时的「连接你的第一个模型」页面 |
| `16-streaming-stop.png` | 流式生成中：发送按钮变为停止，输入框显示生成提示 |
| `17-error-recovery.png` | 限流错误卡片：分类、提示与「重试」按钮 |
| `18-model-menu.png` | 顶部模型下拉（按服务商分组） |
| `19-usage-popover.png` | 单条回答的用量详情（模型、Token、单价快照、估算费用） |
| `20-switch-provider.png` | 跨服务商切换模型时的确认弹窗（新建空白对话 / 携带历史继续） |
| `21-tauri-linux-first-run.png` | 真实 Tauri 2 调试构建（Linux WebKitGTK + Xvfb）首次启动界面 |

---

## 技术架构

```
YuAI/
├─ src/                     Vue 3 前端（仅界面与本地状态）
│  ├─ components/           侧栏、顶栏、对话流、消息、输入框、设置、用量、确认框、通知
│  ├─ stores/app.ts         全局响应式状态与所有业务动作
│  ├─ lib/                  bridge（invoke / 事件）、mock（仅开发）、markdown、format、clipboard、types
│  ├─ styles/               tokens（明暗主题变量）、base、markdown
│  └─ assets/brand/         YuAI-transparent.png（界面标识）、yuai-mark.png、favicon
├─ src-tauri/               Tauri 2 壳：命令、后台生成任务、应用状态
│  ├─ src/commands.rs       invoke 命令（服务商、会话、发送、停止、备份、用量、更新……）
│  ├─ src/generation.rs     后台流式 / 非流式生成，事件 yuai://chat
│  ├─ src/state.rs          Store、凭据存储、HTTP 客户端缓存、取消令牌
│  ├─ capabilities/         Tauri 权限（仅对话框与打开外链）
│  ├─ icons/                由 YuAI.ico 等品牌素材生成的 Windows 图标集
│  └─ tauri.conf.json       窗口、CSP、NSIS 打包配置
├─ crates/yuai-core/        与 Tauri 无关的纯 Rust 核心库
│  ├─ endpoint.rs           Base URL 规范化与接口路径解析
│  ├─ openai.rs             请求体构造、流 / 非流响应解析、HTTP 错误分类
│  ├─ sse.rs                SSE 事件边界解析（跨分片 UTF-8）
│  ├─ gateway.rs            reqwest 网关：模型列表、流式、非流式
│  ├─ proxy.rs              直连 / 系统 / HTTP / SOCKS5 客户端与重定向策略
│  ├─ credentials.rs        Windows 凭据管理器（CredWriteW / CredReadW / CredDeleteW）
│  ├─ db.rs                 SQLite 数据结构、版本、检索、用量汇总、备份恢复
│  ├─ usage.rs              费用估算（缺用量 / 单价返回未知）
│  ├─ redact.rs             密钥脱敏
│  ├─ models.rs / error.rs  数据模型与错误分类
│  └─ tests/                本地模拟服务与数据层集成测试
├─ tests/                   前端单元测试（Markdown 安全边界、用量与格式化）
├─ docs/                    品牌原图、图标源文件、界面截图
└─ .github/workflows/       CI（前端 / Rust / Windows 构建）与手动发布
```

**请求链路**：Vue 组件 → `stores/app.ts` → `invoke` 命令 → `src-tauri/commands.rs` 组装上下文、读取凭据、解析接口地址 → `yuai-core::gateway` 发起 HTTPS 请求 → 流式增量通过 Tauri 事件 `yuai://chat` 回传 → 前端只接受与当前请求 ID 匹配的事件 → 结束时把完整版本写入 SQLite 并广播 `done` / `failed`。

**为什么这样分层**：所有网络、凭据、数据库与流式解析都在 Rust 侧，前端拿不到明文密钥，也不直接持有 SQLite；`yuai-core` 不依赖 Tauri，可在任意平台用本地模拟服务做集成测试。

**依赖锁定**：`package-lock.json` 与 `Cargo.lock` 均已提交；CI 使用 `npm ci` 与 `--locked` 语义的 Cargo 构建。

---

## 安全与隐私设计

| 主题 | 实现 |
| --- | --- |
| API Key 存储 | 仅写入 Windows 凭据管理器（Generic Credential，目标名 `YuAI:provider:<随机配置 ID>`）；代理密码使用 `YuAI:proxy`。写入失败直接报错，**不会降级为明文或写入数据库** |
| 前端可见范围 | 服务商对象只含 `key_configured` 与 `key_masked`（如 `sk-••••••abcd`）；输入框保存后不再回显 |
| 密钥不落盘 | 密钥不进入 SQLite、localStorage、导出备份、日志、错误消息或安装包；错误文本经 `redact` 脱敏；`VACUUM INTO` 快照只包含数据库内容 |
| 删除服务商 | 先删除凭据再删除配置；历史会话保留但不再关联该服务商，继续可读 |
| 传输安全 | 强制 HTTPS（仅回环地址允许 HTTP）；拒绝跨主机重定向；修改 Base URL 主机时必须勾选确认并重新输入密钥 |
| 代理 | 手动 / 系统代理均不静默回退直连；代理认证信息单独存放于凭据管理器 |
| 渲染安全 | markdown-it 关闭原始 HTML；DOMPurify 二次净化；仅允许 `https:` / `mailto:` 链接；外链经确认后交给系统浏览器；远程图片默认拦截，开启后也只加载 `https://` 且带 `referrerpolicy="no-referrer"` |
| 本地数据 | 历史保存在本机 SQLite，**数据库本身未加密**（界面中有明确说明）；任何能登录同一 Windows 账户的人都可以读取这些文件 |
| 发送行为 | 发送消息时会把消息正文、上下文与系统提示词发送给你配置的服务商；手动搜索向 DeepSeek 发送关键词，手动检查更新时查询 GitHub，安装包由用户自行下载 |
| 标题生成 | 取首条消息的前若干字符，不调用任何远程接口 |
| 备份 | 备份文件不包含任何密钥；在另一台电脑恢复后，界面会提示重新配置密钥 |

---

## 数据存储位置

Windows 上由 Tauri 的应用数据目录决定，默认为：

```
%APPDATA%\ai.yujian.yuai\yuai.sqlite3       主数据库（WAL 模式）
```

- 恢复前的自动快照：`yuai-pre-restore-<YYYYMMDD-HHMMSS>.sqlite`，与主数据库同目录。
- 手动导出的备份快照：保存到你选择的位置。
- 设置 → 数据与隐私 中会显示实际的数据库路径与大小。
- Linux 开发环境对应 `~/.local/share/ai.yujian.yuai/`。

---

## 开发与构建

前置条件、完整命令与常见问题见 [`BUILD.md`](BUILD.md)。最常用的三条：

```bash
npm ci                 # 安装前端依赖（已锁定 package-lock.json）
npm run tauri dev      # 启动桌面客户端开发模式（Vite + Tauri）
npm run tauri build    # 在 Windows 上生成 NSIS 安装包
```

只预览界面时可直接运行 `npm run dev` 并在浏览器打开 `http://localhost:1420`：开发模式下会启用内存模拟后端（`src/lib/mock.ts`），不会发起任何真实网络请求；生产构建不包含它。

---

## 测试与验收

| 检查 | 命令 | 结果 |
| --- | --- | --- |
| 前端类型检查 | `npm run typecheck` | 通过 |
| 前端单元测试 | `npm test` | 2 个文件 / 16 项通过 |
| 前端生产构建 | `npm run build` | 通过（`dist/` 约 773 kB JS + 87 kB CSS） |
| Rust 格式 | `cargo fmt --all -- --check` | 通过 |
| Rust Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | 通过（0 警告） |
| Rust 测试 | `cargo test --workspace` | 44 项通过（核心库单元 29、模拟服务联调 9、数据层 4、Tauri 命令 2） |
| Tauri 调试构建（Linux） | `npm run tauri build -- --debug --no-bundle` | 通过，二进制在 Xvfb + WebKitGTK 中成功启动 |
| Windows 目标交叉检查 | `cargo check -p yuai --target x86_64-pc-windows-gnu` | 通过（整个工作区，含 Windows 凭据管理器与注册表代码；仅类型检查，未链接） |

完整的命令输出、测试清单、截图说明与**尚未验证的项目**见 [`TEST-REPORT.md`](TEST-REPORT.md)。

---

## 已知限制与未验证项

- 当前为 `alpha` 版本；**Windows NSIS 安装包未在本环境生成**（本环境为 Linux，Windows 安装包由 CI 的 `windows-latest` 任务构建），因此 Windows 上的安装、升级、卸载、WebView2 缺失提示均为未实测项。
- 安装包**未进行代码签名**；「关于」页会如实显示签名状态。首次运行可能出现 SmartScreen 提示。
- 未调用任何真实付费服务商接口；DeepSeek / OpenAI / 自定义接口的兼容性通过本地模拟服务验证。
- 代理（系统代理、HTTP、SOCKS5）与 Windows 凭据管理器的真实运行行为未在 Windows 上实测；Linux 上凭据存储为不支持状态（写入会明确报错，不会降级明文）。
- 100% / 125% / 150% 系统缩放下的界面走查未在真实 Windows 显示环境中完成。
- 支持手动检查更新并打开 GitHub 发布页，见 [配置说明](UPDATE.md)。
- 仅支持单窗口；同一时间只允许一个生成任务（切换会话后其他会话显示生成中标记，但不会并行请求）。

---

## 版本与变更

见 [`CHANGELOG.md`](CHANGELOG.md)。

## 许可

MIT（见 `Cargo.toml` 的 `license` 字段）。品牌标识与图标素材由需求方提供。
