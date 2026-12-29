"""Generate the golden test font subsets (artifacts committed to the repo).

Usage:
    py -3.1 -I tools/golden_fonts.py [--sources DIR] [--fixtures DIR] [--out DIR]

Defaults:
    --sources  %USERPROFILE%/.cargo/git/checkouts/fonts-*/0d2a6da/sources
               (the office-rs/fonts checkout this repo pins)
    --fixtures crates/layout/tests/golden/fixtures
    --out      crates/layout/tests/golden/fonts

Character set = printable ASCII ∪ every character of the fixtures' .md files
∪ the built-in common-CJK table below → chars.txt (committed; drives
determinism). Then pyftsubset runs over NotoSans-Regular.ttf and
NotoSansCJKsc-Regular.otf with fixed flags, and OFL.txt is copied.

Determinism: same inputs → byte-identical outputs. Run the script twice and
compare when changing anything.
"""

import argparse
import glob
import os
import pathlib
import shutil
import sys

from fontTools.subset import main as pyftsubset

# Common simplified-Chinese characters (hand-curated table — the fixture
# .md files add whatever else the corpus needs; keep this list stable,
# changing it re-baselines every golden digest via the font bytes).
COMMON_CJK = (
    "的一是不了人我在有他这为之大来以个中上们到说国和地也子时道出而要于就下得可你年生自会那后能对着事其里所去行过家十用发天如然作方成者多日都三小军二无同么经法当起与好看学进种将还分此心前面又定见只主没公从"
    "行些本把但两由内力它外难现想明关系用利已部情实回证等很给名正新头长问理动手员电起始原水所文呢知立气通重即几制果问解问任提应场二前四六七八九十万亿零乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥"
    "春夏秋冬东南西北上下左右前后内外高低长短大小多少新旧好坏快慢冷热明暗早晚古今中外天地人物山川河海江湖风雨雪云雷电日月星辰石田土木金水火"
    "语言文字数理化生历史地音乐美术体育计算机科学工程技术医法律经济社会管理商业贸易金融政治文化教育科研新闻传媒体艺术"
    "中文标题段落列表引用代码表格分隔图片脚注定义渲染模式源码滚动选择链接锚点方向键位缩放搜索替换保存打开关闭文件编辑视图帮助设置偏好主题颜色字体大小行间距宽度高度位置坐标映射几何摘要黄金基线测试基准性能优化缓存增量重建布局断行空间不足溢出省略号"
    "苹果香蕉橙子葡萄西瓜柠檬草莓桃李杏枣栗核桃茶叶咖啡牛奶面包米饭面条菜肉蛋鱼虾蟹鸡鸭牛羊猪狗猫鼠虎兔龙蛇马猴鸡狗猪"
    "红色黄色蓝色绿色黑白灰紫粉棕金银透明亮暗深浅"
    "一二三四五六七八九十百千万亿零壹贰叁肆伍陆柒捌玖拾佰仟"
    "北京上海广州深圳杭州南京武汉成都重庆西安天津苏州厦门青岛大连哈尔滨沈阳郑州长沙福州合肥昆明贵阳南宁海口拉萨乌鲁木齐香港澳门台湾内蒙古西藏新疆宁夏青海甘肃陕西山西河北河南山东辽宁吉林黑龙江江苏浙江安徽江西湖北湖南广东海南四川贵州云南陕西甘肃"
    "甲乙丙丁戊己庚辛壬癸天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳"
)

ASCII_PRINTABLE = "".join(chr(c) for c in range(0x20, 0x7F))

SOURCES_GLOB = os.path.join(
    os.environ.get("USERPROFILE", str(pathlib.Path.home())),
    ".cargo", "git", "checkouts", "fonts-*", "0d2a6da", "sources",
)

FONT_JOBS = [
    ("NotoSans-Regular.ttf", "NotoSans-golden.ttf"),
    ("NotoSansCJKsc-Regular.otf", "NotoSansCJKsc-golden.otf"),
]

SUBSET_FLAGS = [
    "--layout-features=*",
    "--glyph-names",
    "--symbol-cmap",
    "--legacy-cmap",
    "--notdef-glyph",
    "--notdef-outline",
    "--recommended-glyphs",
    "--name-IDs=*",
    "--name-legacy",
    "--name-languages=*",
]


def collect_fixtures(fixtures_dir):
    chars = set()
    if fixtures_dir.is_dir():
        for md in sorted(fixtures_dir.glob("*.md")):
            chars.update(md.read_text(encoding="utf-8"))
    return chars


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources", default=None)
    parser.add_argument("--fixtures", default="crates/layout/tests/golden/fixtures")
    parser.add_argument("--out", default="crates/layout/tests/golden/fonts")
    parser.add_argument("--chars", default="crates/layout/tests/golden/chars.txt")
    args = parser.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent
    out = root / args.out if not args.out.startswith("crates") else pathlib.Path(args.out)
    chars_path = pathlib.Path(args.chars)
    sources = pathlib.Path(args.sources) if args.sources else None
    if sources is None:
        hits = sorted(glob.glob(SOURCES_GLOB))
        if not hits:
            sys.exit("no office-rs/fonts checkout sources dir found")
        sources = pathlib.Path(hits[0])

    fixtures = root / args.fixtures
    charset = set(ASCII_PRINTABLE) | set(COMMON_CJK) | collect_fixtures(fixtures)
    # Drop control characters; keep everything else as-is.
    charset = {c for c in charset if not c.isspace() or c in "\t\n"}
    text = "".join(sorted(charset))
    chars_path.parent.mkdir(parents=True, exist_ok=True)
    chars_path.write_text(text, encoding="utf-8", newline="\n")
    print(f"chars.txt: {len(text)} characters -> {chars_path}")

    out.mkdir(parents=True, exist_ok=True)
    for src_name, out_name in FONT_JOBS:
        src = sources / src_name
        dst = out / out_name
        pyftsubset(
            [str(src), f"--text-file={chars_path.resolve()}"]
            + SUBSET_FLAGS
            + [f"--output-file={dst}"]
        )
        size = dst.stat().st_size
        print(f"{out_name}: {size} bytes")
        if size > 1_500_000:
            sys.exit(f"{out_name} exceeds the 1.5 MB budget")

    ofl = sources / "OFL.txt"
    if ofl.exists():
        shutil.copyfile(ofl, out / "OFL.txt")
        print("OFL.txt copied")
    print("done")


if __name__ == "__main__":
    main()
