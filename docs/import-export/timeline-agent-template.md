# 用智能体生成标准 v1 时间线

如果智能体能在本机运行 PowerShell 7，优先使用桌面版「··· → 智能体 → 复制提示词」。先核对工作区，再看草案，明确确认后保存。详见[模型与会话](../../rust-timeline/模型与会话.md)。

## 通过文件交换

只有聊天窗口也可以生成可导入的时间线。把[生成规则](../../assets/agent/timeline-rules.md)和你的安排交给智能体，说明想新建大类，还是在已有事项下面增加子项。已有大类的名称和父项路径需与应用内一致。可参考[新建大类](examples/timeline-trip.json)和[在已有事项下添加子项](examples/timeline-under.json)。

请对方返回一个标准 v1 JSON 文件或代码块。打开「··· → 导入 / 导出」，选择文件或粘贴回复。预览中检查名称、日期、重复项和父子范围。确认后整批导入，必要时可撤销。

## 本机检查

在解压目录执行以下命令，把文件路径换成实际路径。

~~~powershell
.\check-timeline-import.exe .\timeline.json
~~~

检查器能核对文件结构和文件内的时间关系。目标是否存在、已有计划是否重名，仍以实际工作区的预览为准。[查看 JSON Schema](timeline.schema.json)
