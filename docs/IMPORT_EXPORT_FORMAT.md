# 数据结构与导入约定

适用于 Windows 1.0

## 1. 当前状态

- 打开「··· → 导入 / 导出」，选择标准 v1 JSON 文件或粘贴内容。先预览，核对无误再确认。
- 使用智能体时，可选[命令行草案或文件交换](import-export/timeline-agent-template.md)。
- **本地数据是快照 v6**（第 2 节）。时间线事项只存一份；日、周、月、年视图里看到的时间线事项都是从它投影出来的，在这些视图里的修改写回同一份数据（第 4 节）。
- 在「导出标准 v1」中选择大类，复制 JSON 或保存为文件。导出的大类不含全部工作区数据，备份请保留完整目录。
- 旧的纯文本格式（`[Schedule]` / `[Timeline]` / `[Tasks]`）和旧 JSON 解析器继续保留，只作兼容基础，没有界面入口（第 5 节）。

## 2. 本地快照 v6（后端数据）

Rust 后端把整份工作区写入 `%LOCALAPPDATA%\\SuperTimeline\\workspace.json`。会话和草案分别写入同目录下的 `assistant/sessions/` 与 `assistant/drafts/`。结构：

```json
{
  "version": 6,
  "schedules": [],
  "timelines": [
    {
      "id": "timeline-1790000000000-1",
      "title": "26 年旅游规划地",
      "category": "rest",
      "color": "green",
      "position": 3,
      "description": "",
      "tasks": [
        {
          "id": "task-1790000000000-7",
          "title": "湖边骑行",
          "grain": "time",
          "start": "2026-09-24",
          "end": "2026-09-24",
          "startTime": "14:00",
          "endTime": "16:30",
          "completed": false,
          "color": "sky",
          "notes": "活动",
          "importId": "import-1790000000000-3",
          "updatedAt": "2026-09-26T10:30:00.000",
          "children": []
        }
      ]
    }
  ],
  "timelineImports": [
    {
      "id": "import-1790000000000-3",
      "importedAt": "2026-09-26T10:30:00.000",
      "planId": "timeline-1790000000000-1",
      "parentId": "task-1790000000000-2",
      "createdPlan": false,
      "itemCount": 10,
      "fileName": "达里湖一日.json",
      "generator": "某个 agent"
    }
  ],
  "fixedItems": []
}
```

### 大类 `timelines[]`

| 字段 | 说明 |
|---|---|
| `id` | 唯一；空或重复时读入会补成 `legacy-plan-<序号>` |
| `title` | 名称 |
| `category` | `self` / `social` / `rest`。**v6 起是正式字段**：大类里带起止时刻的事项按它计入日、周的时长统计，也决定它们在日视图里放进哪一块时间板 |
| `color` | 慕尼黑七色键名：`coral` / `sky` / `yellow` / `green` / `pink` / `blue` / `silver` |
| `position` | 站牌顺序，写入前重排为 0…n-1 |
| `tasks` | 一级事项 |
| `description`、`backgroundImage` | 兼容字段，没有界面 |

### 事项 `tasks[]` 与 `children[]`（同一结构，组成一棵树）

| 字段 | 说明 |
|---|---|
| `id` | 在全部大类里唯一；空或重复时读入会补成 `legacy-<大类序号>-<序号>` |
| `title`、`notes` | 名称与卡片说明行 |
| `grain` | `none` / `year` / `month` / `day` / `time` |
| `start`、`end` | 含端点的 `YYYY-MM-DD`。年份存整年，月份存月初到月末（被上级裁剪过的“部分”月存裁剪后的起止），时刻的起止都是当天 |
| `startTime`、`endTime` | 只有 `time` 才有；`HH:MM`，结束可以是 `24:00`，可以没有结束 |
| `viaWeek` | 日期段是按周号选出的 |
| `completed` | 完成状态 |
| `color` | 省略表示跟随最近一个设置过颜色的上级，上级都没有时跟随大类 |
| `importId` | **v6 新增**。来源：省略是手动添加，否则指向 `timelineImports[].id` |
| `updatedAt` | **v6 新增**。最后一次修改名称、时间、完成状态、颜色或说明的时间；旧数据没有 |
| `children` | 子项 |
| `progress`、`backgroundImage` | 旧版兼容字段；`progress` 只在大于 0 时写出 |

### 导入记录 `timelineImports[]`（v6 新增）

每次导入一条，按导入先后排列。`planId` 是导入到的大类，`parentId` 是挂到的事项（省略表示作为一级事项），`createdPlan` 表示大类是这次新建的。撤销导入时按 `importId` 找回这次加入的全部事项。

### 规则（保存和读入时都成立）

- 子项的粒度与范围按 Rust 时间线规则检查：子项比上级更细，并落在上级的时间之内；只有开始时刻的项按“同层下一项 → 上级的下一项 → 上级结束 / 当天结束”确定子项的时间窗。规则表见[生成规则](../assets/agent/timeline-rules.md)。
- 读入时的修复：空 / 重复 ID 补齐；站牌顺序重排；无效颜色当作“自动”；无效或矛盾的时间按最接近的有效时间处理；**一级事项读到时刻时改为当天**（一级事项不能是时刻）。已经保存的数据不会因为规则变严而被删除。
- 版本迁移：没有 `grain` 字段的是 v4 及更早的事项，按旧语义迁移（见下）。v5 读入后只多出 v6 的可选字段，结构不变。
- 使用命令行迁移旧快照时，会保存原文到工作区的 legacy-original.json。同名文件内容不同时，使用带编号的文件名。
- 旧版应用读 v6：v5 应用能读出全部时间线字段（忽略 `importId`、`updatedAt`、`timelineImports`），但它一旦保存就会丢掉导入记录；更早的版本还会丢掉子项、时刻和颜色。

### v4 及更早的时间线迁移

- 没有 `grain` 字段的是旧版事项：节点（或只有日期）→ 单日；时间段 → 含端点的日期段；缺结束的时间段沿用旧读法的“开始后一天”；读不出开始日期 → 未定时间；`progress ≥ 1` → 已完成；旧事项里的时刻不保留。
- 旧大类没有 `color` 时按类别换算：自我 → 珊瑚红，社会 → 草绿，休息 → 天蓝；没有 `position` 时按原列表顺序。

## 3. 时间线导入文件（标准文件 v1）

- 交给 agent 的说明：[import-export/timeline-agent-template.md](import-export/timeline-agent-template.md)；随应用发布的生成规则：[assets/agent/timeline-rules.md](../assets/agent/timeline-rules.md)
- 结构定义（JSON Schema）：[import-export/timeline.schema.json](import-export/timeline.schema.json)
- 示例：[新建大类](import-export/examples/timeline-trip.json)、[挂到已有事项下面](import-export/examples/timeline-under.json)
- 本地检查：`check-timeline-import.exe 文件.json`（与应用导入时的检查相同；`under` 指向的已有事项当作不设时间）

要点：

- UTF-8 JSON（可以带 BOM）。粘贴的内容不是以 `{` 开头时（例如 agent 的整段回复），取第一个 json 代码块，没有代码块时取第一个 `{` 到最后一个 `}`。最外层 `format: "super-timeline/timeline"`、`version: 1`、`plan`、`items`，可选 `under`、`generator`、`about`、`sources`、`generatedAt`。
- 事项字段是本地快照事项字段的子集：`title`、`grain`、`start`、`end`、`startTime`、`endTime`、`notes`、`color`、`completed`、`cover`、`children`。`cover` 至少包含 `title`，还可包含 `url`、`sourceUrl`、`sourceTitle`、`kind`。月份写 `YYYY-MM`，年份写 `YYYY`，导入时换算成快照里的起止日。不接受其他字段（包括 `id`）。旧文件省略 `cover` 时应用会生成标题封面，新的 agent 任务包会要求显式提供它。
- 导入语义：
  1. 按名称找大类：已有同名大类时并入（不改它的颜色与类别），没有时新建并排在最后；有重名大类时拒绝。
  2. `under` 按标题逐级找上级事项，每一级必须恰好找到一个。
  3. 逐项按时间线的保存规则检查，**全部通过才导入**，否则列出每一个问题（带位置，例如 `items[1].children[2]「晚饭」：…`）。
  4. 每个事项换成新的本地 ID，记下 `importId` 与 `updatedAt`，并写一条导入记录。
  5. 导入后聚焦到这个大类；底部栏上方居中的提示里可以撤销（删掉这次导入的事项；大类是这次新建且已空时一起删掉）。提示 6 秒后自动消失，指针停在上面时保留。
- 限制：一个文件最多 1000 项、12 层；标题最多 60 字，说明最多 200 字（换行合并成“ · ”）。

## 4. 日、周、月、年视图里的时间线事项

时间线事项不复制成日程。Rust 的时间线投影模块把时间线事项转换为带稳定链接的日程读模型，各页面用自己的界面显示和编辑。

日、周、月、年页只展示本期内有明确时间的事项。只确定月份的事项不会自动分到某一天。导入保留原有粒度、起止和父子关系。用于校验的时间范围不代表子项已排期。月份字段中的月初、月末只表示月份边界。

只有同时填写了起止时刻的事项才按所属类别计入时长统计。只有开始时刻的事项、全天日期、月份、年份和未设时间的事项均不计时。

- 在这些视图里的修改按事项 ID 写回时间线，并按时间线的规则再检查一次：
  - 编辑框：时间线事项打开同一个编辑框的“时间线事项”模式，只改名称、时间和备注；时间类别跟随大类、颜色跟随时间线，重复规则不适用。时刻不能跨过午夜；月份项的时间只在时间线里改。
  - 勾选完成、删除（连同子项，确认框会写明）、周视图的快速编辑与拖动（可撤销）都作用在时间线事项上。
  - 不合规时不写入，底部提示原因（例如“需要在 10.04 当天”）；把时间线事项拖到别的时间类别会被拒绝，提示去时间线里修改大类。
- 大类的时间类别在时间线「管理大类」里修改（点站牌或站牌上的铅笔按钮），新增大类时也可以选。

## 5. 旧格式（保留的解析基础，没有界面入口）

### 纯文本（UTF-8 `.txt` / `.md`）

支持 `[Schedule]`、`[Timeline]`、`[Tasks]` 三个分区，分隔符为 `|`：

- `Schedule`：标题｜开始｜结束｜类别｜重复｜重复至｜备注｜背景
- `Timeline`：计划标题｜类别｜描述｜背景
- `Tasks`：计划标题｜任务标题｜类型｜开始｜结束｜进度｜备注｜背景

`Tasks` 只能表达一级事项的节点和时间段，没有子项和时刻。规则与示例见 [SPEC.md](import-export/SPEC.md)、[template.txt](import-export/template.txt)、[导入.md](import-export/导入.md)。
