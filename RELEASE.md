# 超级时间线 1.0

Windows x64 正式版。下载 `SuperTimeline-1.0-windows-x64.zip`，完整解压后双击 `super-timeline.exe`。本版没有安装向导，程序未做代码签名。

## 从一年的计划走到今天

- 用时间线拆解长期计划，再用日、周、月、年视图逐步安排。调整其中一页，其他视图会同步更新。标准 v1 JSON 支持导入预览和按大类导出。
- 在「··· → 智能体」里复制提示词，即可让能运行本机 PowerShell 7 的智能体查看指定工作区。命令执行完即退出，MCP 默认关闭，可手动连接。
- 需要调整计划时，先看改动草案。确认后可回读，也可以撤销。普通日程管理无需配置模型。
- 演示包含临摹、版画、自然笔记和旅行计划。85 张配图来自克利夫兰艺术博物馆的 CC0 开放馆藏，出处随包提供。

## 升级与试用

先关闭旧版，备份整个工作区，再把新版解压到新文件夹。默认数据目录是 `%LOCALAPPDATA%\SuperTimeline`。如果你在程序旁使用 `data` 文件夹，请保留并备份它。演示和自己的日程分开保存。

已有演示会沿用旧内容，部分旧封面可能不显示。想直接查看新样例，可在解压目录打开 PowerShell，用未用过的文件夹启动。

```powershell
.\super-timeline.exe --demo --data-dir (Join-Path $PWD 'demo-1.0')
```

## 下载与校验

- `SuperTimeline-1.0-windows-x64.zip` 包含桌面程序、三个命令行工具、使用说明和许可材料。
- `SuperTimeline-1.0-source.zip` 是与本版对应的完整项目源码，包含构建脚本、依赖锁文件和演示资源。原创代码采用 GPL-3.0-only。
- 用 `Get-FileHash .\SuperTimeline-1.0-windows-x64.zip -Algorithm SHA256` 计算文件摘要，与 `SHA256SUMS.txt` 中对应的一行比较。
