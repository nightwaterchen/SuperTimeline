# 超级时间线 · SuperTimeline

> 这是一个与人工智能结合的日程软件，在保留传统日历界面的基础上把事项串联在时间线上。
> 你可以让模型为你规划一整条长期行动（观影计划、每日新闻、健身计划……），配合信息源，甚至打造自己的个人媒体工具。

<a href="docs/images/timeline-demo.gif?raw=true"><picture><source type="image/webp" srcset="docs/images/timeline-demo.webp"><img src="docs/images/timeline-demo.gif" alt="超级时间线演示：差速滚动与层级展开" width="800"></picture></a>

除了规划未来，它也适合整理过去的事件——回顾并确认自己的经历，帮助模型更好地理解你，或者只是单纯地怀念。

我们在社交媒体上刷到的内容，很大程度上受推荐算法左右，很难了解或调整背后的筛选规则。**超级时间线本身只是一个纯粹的呈现工具**：随着模型能力增强，你可以自己决定信息源和筛选规则，让模型作为收集者与秘书去搜集整理，再在这里清晰地看出来。

---

## 快速开始

支持 **Windows x64**（1.0 · GPL-3.0-only）。

1. 前往 [Releases](https://github.com/nightwaterchen/SuperTimeline/releases/tag/v1.0) 下载 `SuperTimeline-1.0-windows-x64.zip`，完整解压到新文件夹。
2. 双击 `super-timeline.exe` 启动（保留同级的 `timeline-assistant.exe`，智能体入口会用到它）。
3. 首次打开会进入演示数据：**单击**卡片进入下一层，**双击**设置时间；点击右上角「**退出演示**」即可开始记录自己的日程（随时可在「···」中切回演示）。

## 核心功能

- **多层级时间线与日历联动**：时间线按大类排列事项，展开卡片逐层细化到具体日期；日 / 周 / 月 / 年视图共用同一份数据，日页支持「全天拼接」把多类安排放进同一时间轴。
- **接入自己的 AI 智能体**：日程功能可完全离线独立使用；需要 AI 协助生成时间线时，打开「··· → 智能体 → 复制提示词」发给能运行 PowerShell 7 的本地智能体——先预览草案，你确认后才会写入（MCP 默认关闭，详见 [会话与授权说明](rust-timeline/模型与会话.md)）。
- **标准 JSON 导入与导出**：支持按大类导出或整批校验导入（[格式说明](docs/IMPORT_EXPORT_FORMAT.md)）。

更多界面截图：[时间线](docs/images/timeline.png) · [日视图](docs/images/day.png) · [周视图](docs/images/week.png) · [月视图](docs/images/month.png) · [年视图](docs/images/year.png) · [1.0 发行说明](RELEASE.md)

<details>
<summary>进阶说明：数据目录、升级与从源码构建</summary>

### 数据目录与升级

- 默认保存在 `%LOCALAPPDATA%\SuperTimeline`；如果程序旁已有 `data` 文件夹则自动走便携模式，也支持用 `--data-dir <绝对路径>` 指定目录。
- 升级前请先关闭程序并备份工作区，再将新版解压到新文件夹。
- 想查看全新演示数据，可在解压目录执行：
  ```powershell
  .\super-timeline.exe --demo --data-dir (Join-Path $PWD 'demo-1.0')
  ```

### 从源码构建

需要 Windows x64、PowerShell 7、Rust MSVC 工具链、VS C++ 桌面开发组件及 Windows SDK：

```powershell
Set-Location .\rust-timeline
cargo build --release --locked --all-features --bins
cargo test --release --locked --all-features
```

更多工程脚本说明见 [rust-timeline/README.md](rust-timeline/README.md)。

</details>

## 开源许可

本项目采用 [GPL-3.0-only](LICENSE) 开源许可。
