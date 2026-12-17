# 手动更新

打开设置 → 关于 → 检查更新。测试版默认勾选「同时接收测试版」。检查最近 100 条公开 GitHub Releases。发现更高版本后点击「前往 GitHub 下载」。应用不会下载或运行安装程序。

发布时确认 main 最新 push CI 成功，然后在 Actions → Release → Run workflow 选择 main，输入 v1.0.0-alpha.4 和 PUBLISH。该操作将创建预发布，上传 NSIS 安装包与 SHA256SUMS.txt。无需配置更新密钥。后续发布请同步改项目版本与 RELEASE.md。

在发布页下载 exe 和校验文件，核对 SHA256。先备份重要数据，完全退出 YuAI，使用原账户覆盖安装，避免卸载或清空数据。启动后检查版本、历史记录及服务商配置。
