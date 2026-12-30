# 超级时间线 Windows 桌面端与 Rust 后端

桌面端使用 Rust 和 eframe/egui。下面的命令在本目录的 PowerShell 7 中执行。生成的四个程序应放在同一目录。

- `super-timeline.exe` 打开本地时间线、日、周、月和年视图。用右上角的「···」设置三类日程的色系、纹样、明暗与减弱动态。
- `timeline-assistant.exe` 与桌面程序放在同一目录。打开「··· → 智能体 → 复制提示词」，发给能运行本机命令的智能体，即可按[随程序提供的 Skill](skills/super-timeline/SKILL.md) 调用 `agent` 命令。每次执行后退出。保留本机交互式对话和可选 MCP，详见[模型与会话](模型与会话.md)。
- `check-timeline-import.exe 文件.json` 离线检查标准 v1 时间线。
- `super-timeline-data.exe` 提供旧数据检查、迁移预览和迁移命令。不带参数运行可查看用法。

默认工作区优先使用程序同级已存在的 `data/` 目录（便携模式），否则自动使用 `%LOCALAPPDATA%\SuperTimeline`。确认和撤销期间独占工作区，冲突时保留原草案。智能体负责订阅和筛选来源，获授权后调用 `source_update` 写回指定事项。MCP 默认关闭，需要时展开「MCP 连接器」并手动连接。

## 桌面版

在本目录用 PowerShell 构建。桌面版沿用原有的工作区、投影、导入校验和撤销逻辑。窗口使用 eframe / egui 原生绘制，不启动网页服务。界面字体为 Noto Sans SC，Regular 和 Bold 两个字重编进程序，不读系统字体，由 `tooling/build_fonts.py` 生成。

~~~powershell
.\build.ps1 -Action build -Release -CargoArgs @('--features','desktop','--bins')
.\build.ps1 -Action test -Release -Offline -CargoArgs @('--features','desktop','--bin','super-timeline')
$desktop = '.\target\release\super-timeline.exe'
& $desktop --demo
~~~

| 启动方式 | 数据和用途 |
| --- | --- |
| 直接运行 | 首次打开进入演示，右上角可一键退出。退出时，自己的工作区会沿用演示当前的明暗、背景和配色，日程和其他设置保持独立。此后打开自己的工作区，使用本机日期。从「···」可随时进入或退出演示。 |
| `--data-dir <测试目录>` | 在指定的绝对路径下读写工作区。首次启动和演示隔离规则相同。 |
| `--demo` | 固定在 2026-09-24 13:10。使用 `--demo-clock HH:MM` 可更换这一天的时刻。使用演示时间线、50 条日程（含 5 件待定）和 7 项固定事项，演示数据与偏好单独保存在工作区下的 `demo/workspace.json`，重新进入会保留改动。 |
| `--demo --view week --light --size 960x740 --capture .\preview.png` | 从原生窗口导出截图并退出。带 `--demo` 的截图、检查和自动巡检只用临时样例，不改动两个工作区。可用 `timeline`、`day`、`week`、`month`、`year`，演示默认深色。 |
| `--demo --smoke-tour .\smoke-out` | 用临时演示核对五个视图、最小化还原、窄窗日页和导出窗口，保存 7 张截图。 |
| `--smoke-tour .\smoke-window` | 用内置样例核对智能体窗口的临时预览、类别、外观、节假日和事项回顾，保存 5 张截图。加 `--data-dir` 时只读取指定目录的 `workspace.json` 快照，缺少事项时展示新增大类。巡检不打开默认数据目录，不确认草案，不更改连接配置。 |

用 Ctrl+1 至 Ctrl+5 切换视图，Ctrl+N 新增，Ctrl+逗号打开设置，编辑时 Ctrl+Enter 保存，Ctrl+Z 撤销最近一次数据更改。重复日程可选仅本次或整个系列。标准 v1 时间线可选择文件或粘贴回复，整批检查通过后需确认导入。「智能体」可以复制提示词，由你选择发送给哪个智能体。

在「新增大类」中，点击名称下方的「查看智能体提示词」。已填的名称会带进提示词，留空时智能体会先询问。点击「复制提示词」后，把内容发给能在本机运行命令的智能体。关闭提示词可以继续编辑，预览和复制都不会创建大类。

点击顶栏的太阳或月亮，新主题从按钮中心向外展开。在外观设置中开启「减弱动态」会直接切换。窗口按钮并入顶部导航，拖动顶栏空白处或日月弧线可以移动窗口，双击可最大化或还原，沿边缘和四角拖动可以调整大小。窄窗时弧线和日期翻页放在第二行。白天显示日出日落，夜间显示月出月落。日月位置跟随本机时刻，按 Windows 地区和时区估算，不申请精确定位。演示模式固定在白天。

演示版的七个大类共用 2026、2027 两年的时间线，在年页翻到下一年可查看全年安排。可核实的作品和地点使用[真实配图及出处](fixtures/photos/README.md)，日常、工作和未核实的事项留空。正式工作区沿用信息源关联的本地封面，演示数据不会写入正式库。

## 日历与时间线

- 日、周、月、年共用周页表头，日期说明旁的小圆环在切换页面时保持原位。悬停日期可查看日程起止时间、完整周日期、当月件数与待付金额或当年完成数。日页使用整窗宽度排列日程，类别时长留在各列顶部。用左右方向键、顶部翻日按钮或月页选择日期。
- 双击时间线卡片可设置时间。右键和 Esc 按同样的顺序返回，先放弃未提交的时间输入，再收起时间面板，随后逐层退出。已打开的菜单和对话框优先处理操作。
- 日、周圆环按时长统计。日页从当天的日程起点算到次日同一时刻。每一类中重叠的分钟只计一次，全天项与时间点不占时长。悬停抬起该类，查看日程名称、计入时长及其占该类的比例。开启「减弱动态」仍可悬停查看详情。
- 月、年圆环按当页事项计件，排除睡眠和睡前准备。月历包含「＋几项」里的内容、账单、待定和仅定月份的计划。跨日事项在当页只算一件，每次重复排期各算一件，悬停时按原日程合并显示次数。年页按筛选后的主条目、每年重复事项和待定事项计数，展开子项不重复计数。完成数和圆环使用同一份清单。
- 固定支出在原到期日作为所属类别的全天卡片出现。点卡片可编辑，勾选可标记已付。日页、全天拼接和月历共用同一笔付款记录。逾期账单仍在原日期，日页底部只保留待定事项。
- 月历按周一到周日排成七列。点日期进入当天，点事项编辑，点「＋几项」展开列表。仅定月份的计划和待定事项保留在月历下方。可用左右方向键或 Page Up、Page Down 翻月。
- 年页默认显示「全部」，可按自我、社会、休息和自建类别切换。窄窗口使用下拉菜单。在「新增事项」里点「＋ 新增大类」，建好后回到原表单并选中新大类，取消则保留原选择。当前类别还没有大类时，先建大类再填事项。
- 演示中，旅行计划归休息，工作项目、家庭与生活归社会，其余四个大类归自我。重新打开旧演示时只校正仍用旧默认归属、名称与编号均匹配的样例，保留手动设置的类别。正式工作区不做这种调整。

## 构建和验证

在本目录的 PowerShell 中执行。构建脚本通过 rustup 和 vswhere 查找工具链。需要手动指定时，用 `-Toolchain` 指向含 cargo.exe 和 rustc.exe 的目录，`-VsDevCmd` 指向 VsDevCmd.bat。可通过 `-BuildRoot` 指定独立的构建输出目录。验证脚本需要 Python 3。

~~~powershell
.\build.ps1 -Action build -Release -CargoArgs @('--all-features','--bins')
.\build.ps1 -Action test -Release -Offline -CargoArgs @('--lib')
python -B -X utf8 .\tooling\verify_agent.py .\target\release\timeline-assistant.exe .\verify-out
python -B -X utf8 .\tooling\verify_assistant.py .\target\release\timeline-assistant.exe .\verify-out
~~~

构建桌面版和三个命令行工具后，可在 Windows 桌面会话中跑全量回归。巡检脚本在独立目录里放置临时程序和虚构草案，比较每轮前后的目录、文件内容及修改时间。

~~~powershell
.\build.ps1 -Action fmt
.\build.ps1 -Action clippy -Release -Offline -CargoArgs @('--all-features','--all-targets','--','-D','warnings')
.\build.ps1 -Action test -Release -Offline -CargoArgs @('--all-features','--no-fail-fast')
.\build.ps1 -Action test -Release -Offline -CargoArgs @('--features','desktop','--bin','super-timeline','--','--ignored','--nocapture')
python -B -X utf8 .\tooling\verify_smoke_tour.py .\target\release .\verify-out
~~~

日、周及时间线的纯数据排布算法仍有独立测试，不引用窗口或渲染库。
