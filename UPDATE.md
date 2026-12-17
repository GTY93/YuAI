# YuAI 1.0.0-alpha.2 在线更新

## 上传和构建

将压缩包解压，把内部文件按原路径覆盖到 GTY93/YuAI 的 main。不要多套一层目录。网页上传若忽略隐藏目录，请在仓库中单独打开 .github/workflows/release.yml 编辑覆盖。保留原 ci.yml。无需改本机聊天数据。

先看 Actions → CI。普通 CI 不需要签名密钥，只用于测试界面和构建。正式使用请安装 Release 产物。旧 alpha.1 无法自我升级。

## 一次性配置

在可信的 Windows 电脑安装 Node.js 22 和 npm。打开 PowerShell，在仓库外执行以下命令。密钥只生成一次，已有同名文件时不要覆盖。按提示输入并确认非空强密码，勿截图分享输出。

```powershell
npx.cmd --yes @tauri-apps/cli@2.13.1 signer generate -w "$HOME\yuai-update.key"
```

在 GitHub 仓库 Settings → Secrets and variables → Actions 配置下表。文件用记事本打开，复制完整的单行文本，不要填路径。妥善离线备份私钥和密码，切勿上传到源码、聊天或日志。丢失或更换私钥后，原客户端可能需要手动重新安装。

| 位置 | 名称 | 值 |
|---|---|---|
| Variables → New repository variable | YUAI_UPDATE_PUBLIC_KEY | yuai-update.key.pub 内容 |
| Secrets → New repository secret | TAURI_SIGNING_PRIVATE_KEY | yuai-update.key 内容 |
| Secrets → New repository secret | TAURI_SIGNING_PRIVATE_KEY_PASSWORD | 生成密钥时输入的密码 |

限制仓库写权限，保护 main 和工作流。发布任务会接触签名私钥，运行前请审查变更。

## 发布

1. 确认仓库与 Release 可公开读取，且当前 main 的 push CI 已通过。私有仓库的匿名请求会失败。请勿将 GitHub Token 放进客户端。
2. Actions → Release → Run workflow，选择 main，输入 v1.0.0-alpha.2 和 PUBLISH。只在准备公开发布时执行。
3. 检查预发布页含 YuAI-x64-setup.exe、同名 .sig、latest.json、SHA256SUMS.txt。下载 exe，使用 Get-FileHash 校验 SHA256，退出旧程序后覆盖安装。保留应用标识和数据目录，建议先用软件的数据备份功能。Tauri 更新签名与 Windows 代码签名独立。
4. 后续同步修改 package.json、package-lock.json、Cargo.toml、Cargo.lock、src-tauri/tauri.conf.json 版本号和 RELEASE.md。相同密钥发布更高版本。不要复用旧标签。

## 验收

在 Release 版打开设置 → 关于。默认启动检查，预发布构建默认包含测试版，正式版默认只查稳定版。查询最近 100 条公开发布记录。关闭启动检查后仍可手动查询。跳过仅隐藏指定版本的启动提醒。查询及下载使用网络设置，不向 GitHub 发送模型密钥。旧 update_endpoint 不再使用。

用下一版验证显示日志、下载进度、安装及重启，检查历史对话、主题和服务商凭据。另在隔离测试环境中确认错误签名不能安装、断网可重试、生成中不能升级。不要破坏公开版本做测试。

本次已通过前端 17 项测试、前端构建、临时文件签名及清单生成、工作流 YAML 解析。Rust 编译、Windows NSIS 和跨版本升级尚待 CI 与实机验证。
