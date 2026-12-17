> alpha.3 已通过 20 项前端测试和生产构建，浏览器模拟验证文本插入和模型搜索。Rust 测试、Windows 版本和实际服务调用待验证。

> 以下为 alpha.1 历史记录。alpha.2 验证范围见 UPDATE.md。

> 修订说明：下方原报告仅适用于原版。修订版更改了 Windows 安装包收集路径、发布校验及流式请求取消处理。前端未改动，本次复测 16 项通过，构建通过。工作流 YAML、校验步骤 Bash 语法和版本匹配脚本通过。修订后 Rust 编译、取消操作、Windows 打包和 GitHub 发布待验证。

# YuAI 测试报告

- 版本：`1.0.0-alpha.1`
- 报告日期：2026-12-17
- 结论：**前端类型检查、单元测试、生产构建、Rust 格式 / Clippy / 44 项测试、Linux 下 Tauri 调试构建与真实运行时启动均已通过；Windows 安装包与 Windows 专有运行时（WebView2、凭据管理器、系统代理、真实服务商）尚未实测，详见第 9 节。**

---

## 1. 测试环境

| 项目 | 值 |
| --- | --- |
| 操作系统 | Ubuntu 22.04 x86_64（容器，无物理显示器） |
| Node.js / npm | v22.22.3 / 12.2.1 |
| Rust / Cargo | rustc 1.99.1 (58cf8f9c3 2026-10-13) / cargo 1.99.1 |
| 桌面框架 | Tauri 2（`tauri 2.13.1`、`tauri-plugin-dialog`、`tauri-plugin-opener`） |
| WebView | Linux：WebKitGTK 4.1；Windows：WebView2（未在本环境运行） |
| 前端 | Vue 3.5、Vite 7、TypeScript 5.8、Vitest 3.2、jsdom 26 |
| 浏览器走查 | Playwright + 无头 Chromium（仅用于界面截图与交互走查） |
| 虚拟显示 | Xvfb `1280x860x24`（用于启动 Linux 调试版 Tauri 二进制） |
| 交叉检查目标 | `x86_64-pc-windows-gnu`（`cargo check` 级别） |

> 本环境没有 Windows 机器，也没有任何真实服务商 API Key。所有网络相关测试均针对 `127.0.0.1` 上的本地模拟 HTTP 服务，不会产生费用或访问外网。

---

## 2. 自动化检查结果

| # | 命令 | 结果 | 说明 |
| --- | --- | --- | --- |
| 1 | `npm run typecheck` | ✅ 通过 | `vue-tsc --noEmit`，0 错误 |
| 2 | `npm test` | ✅ 通过 | 2 个测试文件，16 项全部通过（约 0.6 s） |
| 3 | `npm run build` | ✅ 通过 | `dist/assets/index-*.js` 773.33 kB（gzip 266.77 kB）、CSS 87.49 kB，KaTeX 字体与品牌图正常输出 |
| 4 | `cargo fmt --all -- --check` | ✅ 通过 | 无格式差异 |
| 5 | `cargo clippy --workspace --all-targets -- -D warnings` | ✅ 通过 | 0 警告（警告视为错误） |
| 6 | `cargo test --workspace` | ✅ 通过 | 44 项通过：`yuai_lib` 2、`yuai_core` 单元 29、`db_flow` 4、`gateway_mock` 9 |
| 7 | `npm run tauri build -- --debug --no-bundle` | ✅ 通过 | 生成 Linux 调试版二进制 `target/debug/yuai`（约 296 MB，未剥离调试符号） |
| 8 | `cargo check -p yuai --target x86_64-pc-windows-gnu` | ✅ 通过 | 整个工作区（含 `tauri`、`webview2-com`、`yuai-core` 的 Windows 凭据 / 注册表代码）通过类型检查；未做 Windows 链接 |
| 9 | Xvfb 中启动 `target/debug/yuai` 并截屏 | ✅ 通过 | 真实 Tauri + WebKitGTK 窗口成功渲染首屏并创建本地数据库（见第 5 节） |
| 10 | Playwright 界面走查（`shot_final.py`） | ✅ 通过 | 21 张截图，控制台 0 错误，关键交互均符合预期（见第 4 节） |

> 说明：`npm run build` 有一条 Vite 的 chunk 体积提示（未超过配置的 1400 kB 上限，未作为错误处理）。

---

## 3. 测试明细

### 3.1 前端单元测试（`tests/`，16 项）

**`tests/markdown.spec.ts` — Markdown 安全边界（9 项）**

| 用例 | 验证点 |
| --- | --- |
| 禁用原始 HTML，脚本不会进入输出 | `<script>`、`<img onerror>`、`<iframe>` 只作为转义文本出现，DOM 中不存在可执行元素 |
| 拒绝 javascript: 与 data: 链接 | 不生成 `<a>` / `href`，危险协议仅作为普通文字保留 |
| 允许 https 外链并附加安全属性 | `data-external="1"`、`rel="noopener noreferrer nofollow"` |
| 默认阻止远程图片加载 | 不输出 `<img>`，显示「远程图片已阻止加载（host）」与 alt |
| 用户开启远程图片后只加载 https 图片 | `https://` 图片带 `referrerpolicy="no-referrer"`；`http://` 仍被拦截；`data:` 不生成 `<img>` |
| 渲染代码块、语言标签与复制按钮 | `.code-block`、`data-lang`、`data-copy`、highlight.js 标记 |
| 渲染表格并包裹横向滚动容器 | `.table-wrap` + `<table>` |
| 渲染行内公式与块级公式 | KaTeX `class="katex"`、`katex-display` |
| 不会把价格写法误判为公式 | `$5 和 $12，共 $17` 不触发 KaTeX |

**`tests/format.spec.ts` — 用量、日期与错误文案（7 项）**

| 用例 | 验证点 |
| --- | --- |
| 缺少用量时明确未知，不按 0 计算 | 返回 `no_usage`，文案含「未提供」 |
| 缺少单价时无法估算 | 返回 `no_price`，文案含「无法估算」 |
| 按每百万 Token 的单价快照计算费用 | 估算金额与币种符号正确 |
| 金额格式区分极小值与常规值 | 极小费用保留足够精度 |
| 按今天、昨天、最近 7 天、更早分组 | 日期分组边界正确 |
| 保持固定分组顺序并跳过空分组 | 分组顺序稳定 |
| 覆盖需求列出的错误类型 | 各错误类别均有中文标签 |

### 3.2 Rust 测试（44 项）

**`crates/yuai-core` 单元测试（29 项）**

| 模块 | 用例 | 验证点 |
| --- | --- | --- |
| `endpoint` (7) | `deepseek_default_has_no_v1`、`openai_default_keeps_v1`、`custom_prefix_is_preserved`、`full_endpoint_is_not_duplicated`、`missing_scheme_defaults_to_https`、`scheme_rules`、`host_change_detects_host_and_port` | 预设与自定义前缀路径、协议限制（仅 HTTPS 或回环 HTTP）、去重、主机变更检测 |
| `openai` (7) | `body_omits_unsupported_parameters`、`classifies_http_errors`、`error_message_never_leaks_key`、`parses_model_lists`、`parses_non_stream_completion`、`parses_stream_chunks`、`reasoning_only_when_allowed` | 请求体只含受支持参数、HTTP 错误分类、密钥脱敏、模型列表 / 非流式 / 流式解析、推理摘要开关 |
| `sse` (6) | `splits_events_and_handles_done`、`waits_for_event_boundary_across_chunks`、`reassembles_utf8_split_inside_a_character`、`handles_crlf_and_multiline_data`、`tolerates_bom_and_skips_comment_only_blocks`、`rejects_oversized_unterminated_event` | 事件边界、跨分片 UTF-8、CRLF / 多行 data、BOM 与注释、超长事件保护（4 MB） |
| `proxy` (3) | `parses_windows_proxy_server_formats`、`direct_mode_ignores_proxy_fields`、`manual_proxy_requires_host_and_port` | Windows `ProxyServer` 字符串解析、直连忽略代理字段、手动代理参数校验 |
| `redact` (2) | `mask_keeps_edges_only`、`redacts_known_secret_and_patterns` | 掩码只保留首尾、已知密钥与 `sk-` / `Bearer` 模式脱敏 |
| `usage` (3) | `cost_is_unknown_when_usage_or_price_missing`、`accumulator_marks_unknown_instead_of_zero`、`currencies_are_kept_separate` | 缺用量 / 单价记为未知而非 0、多币种分开累计 |
| `gateway` (1) | `decode_event_reads_data_only` | SSE 事件到增量结果的翻译 |

**`crates/yuai-core/tests/gateway_mock.rs` — 本地模拟 HTTP 服务联调（9 项，真实走 TCP）**

| 用例 | 验证点 |
| --- | --- |
| `custom_prefix_keeps_path_and_only_sends_generic_params` | 自定义前缀 `/gateway/v1/` 保留；请求 `/gateway/v1/models` 与 `/gateway/v1/chat/completions`；`Authorization: Bearer …`；分片流式重组为「你好，世界！」；未声明能力时不发 `stream_options` / `temperature` / `max_tokens`；未声明推理时不解析 `reasoning_content` |
| `deepseek_preset_uses_root_paths_and_parses_split_utf8_chunks` | DeepSeek 预设走 `/chat/completions` 与 `/models`（无 `/v1`）；SSE 按 9 字节分片（切断中文多字节字符）仍完整还原正文与推理摘要；`stream_options.include_usage`、`temperature`、`max_tokens` 正确发送 |
| `openai_preset_keeps_v1_prefix_and_supports_non_stream` | OpenAI 预设保留 `/v1`；非流式响应正文、`finish_reason`、`usage` 解析；非流式不发 `stream_options` |
| `http_errors_are_classified_and_never_leak_the_key` | 401→密钥、402→余额、429→限流（可重试）、503→服务端（可重试）、400 上下文过长、404 模型不存在、404 路径错误→配置；所有错误消息与提示均不含密钥或密钥片段 |
| `cross_host_redirect_is_rejected_before_reaching_second_host` | 302 指向另一主机（`127.0.0.1` → `localhost`）时返回配置错误，第二台模拟主机**收到 0 个请求**（凭据未外泄） |
| `same_host_redirect_is_followed` | 同主机相对重定向被正常跟随 |
| `manual_proxy_is_used_and_failure_never_falls_back_to_direct` | 手动 HTTP 代理收到绝对 URI 请求并携带 `Proxy-Authorization`，目标主机收到 0 个请求；代理端口不可用时返回网络错误且目标主机仍收到 0 个请求（不回退直连） |
| `stream_ending_without_done_marker_still_finishes` | 无 `[DONE]`、以 `finish_reason: length` 结束并断开时，EOF 正确收尾，正文完整 |
| `stream_error_object_is_classified_mid_stream` | 流中途返回 `error` 对象时识别为限流错误，已到达的增量不丢失，错误不含密钥 |

**`crates/yuai-core/tests/db_flow.rs` — 数据层（4 项）**

| 用例 | 验证点 |
| --- | --- |
| `versions_usage_and_price_snapshots_survive_reopen` | 建会话 / 系统提示词 / 草稿；流式进度与收尾；重新生成追加版本（2 个版本）并切换激活版本；上下文只取激活版本；中断位置之前的上下文；无用量与无单价分别记为缺失 / 无法估算；关闭重开后数据完整；用量按模型 / 会话 / 月份汇总，CNY 金额精确到 2.8 与 6.8 元；设置新单价不回溯旧快照；错误回答计入请求次数并保留部分内容 |
| `search_rename_pin_and_delete_cleanup` | 中文子串搜索命中标题与正文；无结果与空白查询；标题截断 80 字符、空标题拒绝；置顶；删除会话级联清理消息；删除服务商后会话保留且不再引用 |
| `unfinished_streams_are_marked_interrupted_on_restart` | 关闭重开模拟异常退出：`streaming` 变为 `interrupted`，部分内容保留；中断的残缺回答不进入后续上下文 |
| `backup_validate_restore_keeps_pre_restore_copy_and_rejects_bad_files` | `VACUUM INTO` 备份与校验；恢复后数据回到快照时刻；自动生成恢复前副本且副本可打开、含恢复前数据；非 SQLite / 截断 / 不存在文件被拒绝且不破坏当前数据；清空数据后业务表为空、结构版本保留 |

**`src-tauri` 单元测试（2 项）**

| 用例 | 验证点 |
| --- | --- |
| `commands::tests::compares_versions` | 更新检查的版本比较（含预发布标签） |
| `commands::tests::derives_short_title_from_first_line` | 从首条消息首行生成短标题 |

---

## 4. 界面交互走查（无头 Chromium + 开发模拟后端）

走查对象：`npm run dev` 提供的 `http://localhost:1420`，数据来自仅开发模式存在的内存模拟后端。最终一轮脚本 `shot_final.py` 结果：**控制台错误 0 条**。

| 走查项 | 结果 |
| --- | --- |
| 首屏深色 / 浅色主题 | 配色、对比度、侧栏分组、顶部栏均正常（`01`、`02`） |
| 空对话问候语与三个起点 | 点击「解释代码」只把草稿填入输入框，不发送（`03`） |
| 超宽代码块 | 代码块宽度 820 px，内部 `scrollWidth 2625 / clientWidth 818`，横向滚动且不撑破布局；向上滚动时出现「回到底部」（`12`） |
| 发送与流式生成 | 回车发送后发送按钮变为停止按钮，输入框提示「正在生成回复，点击右侧按钮可停止…」（`16`） |
| 停止生成 | 点击停止后状态标记为「已停止」，版本切换显示 `1 / 2` |
| 重新生成 | 追加第 2 个版本并保留旧版本，可切换激活版本 |
| 跨服务商切换模型 | 弹出「切换服务商」确认框，提供「新建空白对话 / 携带历史继续 / 取消」（`20`） |
| 错误恢复 | 限流错误显示分类标题、说明、建议与「重试」按钮（`17`） |
| 用量详情浮层 | 显示模型、输入 / 输出 / 合计 Token、单价快照、估算费用与生成时间（`19`） |
| 用量统计弹窗 | 本月 / 全部切换，按模型、按会话、按月份表格；缺用量显示「未提供」、缺单价显示「无法估算」（`11`） |
| 设置六个分组 | 服务商列表 / 表单、对话、外观、网络、数据与隐私、关于（`04`–`10`） |
| 添加服务商表单 | 预设卡片切换自动填充默认地址；密钥输入框带可见性开关；Base URL 提示仅 HTTPS；测试按钮有计费提示（`05`） |
| 窄窗口 820×620 | 布局可用、无横向溢出；点击侧栏开关以抽屉形式展开（`13`、`14`） |
| 清空数据 | 确认框二次确认后进入「连接你的第一个模型」页面，侧栏会话清空，弹出「本地数据已清空」提示（`15`） |
| 全局 Esc 行为 | 用量弹窗打开时按 Esc 只关闭用量弹窗、不关闭其下方的设置面板（走查中发现并修复，见第 8 节） |

---

## 5. 真实 Tauri 运行时验证（Linux 调试构建）

| 步骤 | 命令 | 结果 |
| --- | --- | --- |
| 构建 | `npm run tauri build -- --debug --no-bundle` | 成功，`Finished dev profile`，产物 `target/debug/yuai`（309,811,152 字节，未剥离符号） |
| 启动 | `xvfb-run -a -s "-screen 0 1280x860x24" ./target/debug/yuai` | 进程正常存活并被截图；日志仅有 `libEGL warning: DRI3 error`（无头环境无 GPU 加速，属预期） |
| 首屏渲染 | 截图 `docs/screenshots/21-tauri-linux-first-run.png` | 真实 WebKitGTK 窗口显示品牌区、侧栏、「连接你的第一个模型」卡片，跟随系统为浅色主题 |
| 数据目录 | 检查 `~/.local/share/ai.yujian.yuai/` | 自动创建 `yuai.sqlite3`（含 `-wal` / `-shm`），表结构迁移成功 |
| 未配置状态 | 界面显示「添加服务商」 | 与「添加前不会产生任何外部请求」的设计一致 |

**说明**：该验证证明 Tauri 壳、命令注册、数据库迁移、前端资源内嵌与真实 WebView 渲染链路可用；但它是 **Linux + WebKitGTK** 环境，不等同于 Windows + WebView2。Linux 上凭据存储按设计返回「不支持」，因此未在此二进制中测试保存 API Key 的完整流程。

---

## 6. 截图清单与渲染环境

所有截图位于 `docs/screenshots/`。

| 文件 | 内容 | 渲染环境 |
| --- | --- | --- |
| `01-main-dark.png` | 深色主界面 | Chromium 1240×800，开发模拟后端 |
| `02-main-light.png` | 浅色主界面 | 同上 |
| `03-greeting.png` | 问候语与起点 | 同上 |
| `04-settings-providers.png` | 设置 · 服务商列表 | 同上 |
| `05-settings-provider-form.png` | 设置 · 添加服务商表单 | 同上 |
| `06-settings-chat.png` | 设置 · 对话 | 同上 |
| `07-settings-appearance.png` | 设置 · 外观 | 同上 |
| `08-settings-network.png` | 设置 · 网络 | 同上 |
| `09-settings-data.png` | 设置 · 数据与隐私 | 同上 |
| `10-settings-about.png` | 设置 · 关于（含未签名状态与手动检查更新） | 同上 |
| `11-usage.png` | 用量统计弹窗 | 同上 |
| `12-long-code.png` | 超宽代码块横向滚动 + 回到底部按钮 | 同上 |
| `13-narrow-820x620.png` | 窄窗口布局 | Chromium 820×620，开发模拟后端 |
| `14-narrow-drawer.png` | 窄窗口侧栏抽屉 | 同上 |
| `15-connect-empty.png` | 清空数据后的「连接你的第一个模型」 | Chromium 1240×800，开发模拟后端 |
| `16-streaming-stop.png` | 流式生成中（停止按钮） | 同上 |
| `17-error-recovery.png` | 限流错误卡片与重试 | 同上 |
| `18-model-menu.png` | 模型下拉菜单 | 同上 |
| `19-usage-popover.png` | 单条回答用量详情 | 同上 |
| `20-switch-provider.png` | 跨服务商切换确认框 | 同上 |
| `21-tauri-linux-first-run.png` | 首次启动界面 | **真实 Tauri 2 调试构建 + WebKitGTK + Xvfb（Linux）** |

> 截图 `01`–`20` 使用的是开发模式内存模拟数据，仅用于展示界面与交互；`21` 为真实应用启动后的首屏（未配置服务商）。生产构建不包含模拟后端。

---

## 7. 验收项对照

| 验收项 | 状态 | 证据 / 说明 |
| --- | --- | --- |
| 首次启动 | ✅ 已验证（Linux 真实运行时） / ⚠️ Windows 未实测 | 第 5 节：无服务商时显示「连接你的第一个模型」，不发起外部请求；Windows 首次启动待实机验证 |
| API 兼容：DeepSeek / OpenAI / 自定义前缀（本地模拟服务） | ✅ 已验证 | `gateway_mock.rs` 前 3 项：路径、请求体、流式与非流式、用量与推理摘要 |
| 中文输入法与流式分片 | ⚠️ 部分验证 | 跨分片 UTF-8 由 `sse` 单测与 `gateway_mock` 分片测试覆盖；输入法组合期间回车不发送由代码逻辑（`compositionstart/end`、`isComposing`、`keyCode 229`）保证，但**未在真实中文输入法中人工验证** |
| 多会话与切换不串流 | ✅ 已验证 | 数据层测试 + 界面走查；请求 ID 绑定与事件过滤在 `generation.rs` / `stores/app.ts` 中实现 |
| 错误恢复 401 / 429 / 5xx | ✅ 已验证 | `http_errors_are_classified_and_never_leak_the_key`、`stream_error_object_is_classified_mid_stream`、界面错误卡片 |
| 错误恢复：离线 / 网络不可达 | ✅ 已验证（代理不可达场景） | `manual_proxy_is_used_and_failure_never_falls_back_to_direct`；未单独模拟物理断网 |
| 错误恢复：异常退出 | ⚠️ 部分验证 | `unfinished_streams_are_marked_interrupted_on_restart` 验证重启后标记中断并保留内容；未做真实进程强杀端到端测试 |
| 数据保护（密钥、备份、恢复） | ✅ 已验证（单元 / 集成 / 走查） | 密钥仅走凭据存储接口（Windows 运行时未实测）；备份校验、恢复前副本、删除服务商保留历史均有测试 |
| 用量统计 | ✅ 已验证 | `usage` 单测、`db_flow` 用量测试、`format` 单测、界面走查 |
| Windows 安装 / 升级 / 卸载 / WebView2 缺失提示 | ❌ 未验证 | 已提供 NSIS 配置与 CI 构建任务；本环境无法运行 Windows 安装器 |
| UI 截图：浅色 / 深色 / 设置 / 长代码 / 窄窗口 | ✅ 已提供 | 第 6 节；除 `21` 外为 Chromium + 开发模拟后端渲染，已如实标注 |
| CI：前端类型检查 / 测试 / 构建、Rust fmt / clippy / 测试、Windows 构建 | ⚠️ 已编写，未在 GitHub 上实际运行 | 工作流文件位于 `.github/workflows/`；各步骤命令已在本机逐条执行通过 |
| 手动发布且不覆盖已有 Release | ⚠️ 已编写，未实际触发 | `release.yml` 需手动输入 `PUBLISH`、校验 CI 成功记录、检查同名 Release / 标签是否存在 |
| 交付物：源码包、README、BUILD、CHANGELOG、TEST-REPORT、校验和 | ✅ 已提供 | 见仓库根目录及发布包 |

---

## 8. 测试过程中发现并修复的问题

| 问题 | 处理 |
| --- | --- |
| 用量弹窗叠在设置面板上时按 `Esc` 会同时关闭两个弹层 | `SettingsDialog.vue` 的 Esc 处理增加 `state.usageOpen` 判断，交给用量弹窗单独处理；走查复测通过 |
| 异常中断的残缺回答会被当作正常助手消息进入后续上下文 | `db.rs::context_messages` 过滤 `interrupted` 状态；补充测试断言 |
| 流式生成时输入框高度未及时回落 | `Composer.vue` 在 `nextTick` 后重新计算高度 |
| 用量标签在无用量时显示不明确 | `format.ts::usageLabel` 对无用量返回「未提供」，与「无法估算」区分 |
| Markdown 安全测试最初断言过于宽泛（把转义后的纯文本也判为失败） | 调整测试为断言不生成可执行元素 / 危险 `href` / `<img>`，并补充 http 图片拦截用例 |

---

## 9. 未验证项与风险

以下项目**未在本环境验证**，发布前需要在 Windows 实机或 GitHub Actions 上确认：

1. **Windows NSIS 安装包构建**：`npm run tauri build` 在 `windows-latest` 上的实际产物名称、体积与安装过程；本环境仅验证了 Linux 调试构建与 Windows 目标 `cargo check`。
2. **Windows 安装 / 升级 / 卸载**：覆盖安装是否完整保留 `%APPDATA%\ai.yujian.yuai\` 数据；卸载是否按预期保留数据目录；开始菜单与快捷方式行为。
3. **WebView2 缺失提示**：Windows 10 未安装 WebView2 时 `embedBootstrapper` 的静默安装流程。
4. **Windows 凭据管理器运行时**：`CredWriteW` / `CredReadW` / `CredDeleteW` 的真实读写、删除、掩码显示与失败分支（当前仅通过交叉 `cargo check` 验证可编译）。
5. **真实服务商接口**：DeepSeek、OpenAI 与第三方网关的真实鉴权、模型列表、流式响应格式差异、推理字段、用量字段与错误体；未使用任何真实 Key 调用付费接口。
6. **系统代理与 SOCKS5**：Windows 注册表代理读取的实际效果、SOCKS5 认证、系统代理异常时的行为（仅验证了手动 HTTP 代理与「不回退直连」）。
7. **中文输入法**：真实微软拼音 / 搜狗输入法下的组合输入、候选确认与回车行为。
8. **断网 / 进程强杀端到端**：物理断网、生成中强杀进程后重启的完整链路（数据库层已有测试覆盖）。
9. **90 秒流空闲超时**：`ChatStream` 的空闲超时逻辑已实现，但未做 90 秒级实际等待测试。
10. **界面缩放 100% / 125% / 150%**：未在真实 Windows 显示设置下走查；仅在 1× 设备像素比下检查了 1240×800、820×620 两种窗口尺寸。
11. **GitHub Actions 实际运行**：工作流 YAML 未在 GitHub 上触发过；若 `windows-latest` 上 NSIS 或依赖缓存行为有差异，需要在首次运行时调整。
12. **代码签名与 SmartScreen**：安装包未签名，未验证签名后的安装体验。
13. **检查更新**：默认地址为占位仓库，未对真实 GitHub Releases 接口做过端到端检查。
14. **可访问性**：已提供基础 `aria-label`、焦点样式与键盘操作，但未使用屏幕阅读器做系统走查。

---

## 10. 复现测试的步骤

```bash
# 1. 前端
npm ci
npm run typecheck
npm test
npm run build

# 2. Rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 3. Windows 目标类型检查（需要 rustup target add x86_64-pc-windows-gnu 与 mingw 链接器）
cargo check -p yuai --target x86_64-pc-windows-gnu

# 4. Linux 调试构建（可选）
npm run tauri build -- --debug --no-bundle

# 5. 界面截图（可选，需要先启动 npm run dev 与安装 Playwright）
python3 docs/scripts/shot_final.py   # 脚本位于交付包的 docs/scripts/ 下，输出到 docs/screenshots/
```

> 截图脚本依赖 Playwright 与 Chromium，仅用于开发期走查，不参与构建与运行时。
