# Super Timeline Future Text Data Contract

Status: parser compatibility and future import/export design only.
The desktop import and export dialog uses v1 JSON. This text format is for legacy data only.
Encoding: UTF-8. File extension: .txt or .md.

Rules:
1. Sections use this order: [Schedule], [Timeline], [Tasks]. A section may be omitted.
2. A file may start with a section. Comment lines starting with # or // are optional and ignored.
3. Use pipe | as the column separator. Do not use | inside a field. A full row may use Tab instead, but generated files should use pipe.
4. Schedule rows have 8 columns:
   Title | Start | End | Category | Repeat | RepeatUntil | Notes | Background
5. Timeline rows have 4 columns:
   PlanTitle | Category | Description | Background
6. Task rows have 8 columns:
   PlanTitle | TaskTitle | Kind | Start | End | Progress | Notes | Background
7. Category: self | social | rest.
8. Repeat: empty | none | daily | weekly | monthly | yearly. Weekly uses the weekday of Start.
9. Kind: milestone or period. A milestone keeps an empty End column.
10. Date: YYYY-MM-DD or YYYY-MM-DD HH:MM in 24-hour time.
11. Progress: a decimal from 0 to 1 or a percent such as 35%.
12. Background is an optional compatibility field. Leave it empty unless the user supplied an exact URL, file name, path, or text value. The current app does not render it.
13. PlanTitle must be unique in the file. Every task PlanTitle must match a Timeline row.
14. Keep empty trailing columns and their pipes.
15. Do not emit ids, JSON, Markdown fences, or extra sections.
16. Output only the data text when generating a file for the parser.

Self-check:
1. No pipe appears inside a field.
2. Every Schedule row has 8 columns.
3. Every Timeline row has 4 columns.
4. Every Tasks row has 8 columns.
5. Milestone rows contain an empty End field.
6. The output is valid UTF-8 text.

Template: docs/import-export/template.txt
