"""从 Noto Sans SC 可变字体导出桌面版用的 Regular 和 Bold。

用法：python build_fonts.py NotoSansSC.ttf 输出目录（需要 fonttools）
egui 不支持可变字重，也不用 GSUB / GPOS，所以导出单一字重并去掉这些表。
行高改成和微软雅黑相同（1.058 / 0.262），卡片和工具栏的排版按它调过。
"""
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ASCENT, DESCENT = 1.058, 0.262
DROP = ("GSUB", "GPOS", "GDEF", "BASE", "STAT", "vhea", "vmtx", "prep", "gasp")

source, out = Path(sys.argv[1]), Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
for style, weight in (("Regular", 400), ("Bold", 700)):
    font = instantiateVariableFont(TTFont(source), {"wght": weight})
    for tag in DROP:
        if tag in font:
            del font[tag]
    em = font["head"].unitsPerEm
    up, down = round(ASCENT * em), round(DESCENT * em)
    hhea, os2 = font["hhea"], font["OS/2"]
    hhea.ascent, hhea.descent, hhea.lineGap = up, -down, 0
    os2.sTypoAscender, os2.sTypoDescender, os2.sTypoLineGap = up, -down, 0
    os2.usWinAscent, os2.usWinDescent = up, down
    os2.usWeightClass = weight
    names = {1: "Noto Sans SC", 2: style, 4: f"Noto Sans SC {style}", 6: f"NotoSansSC-{style}"}
    for record in font["name"].names:
        if record.nameID in names:
            record.string = names[record.nameID]
    path = out / f"NotoSansSC-{style}.ttf"
    font.save(path)
    print(path.name, path.stat().st_size, len(font.getBestCmap()), "字符")
