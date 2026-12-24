"""Draws the language pills of the READMEs, next to this file, and puts the
bar of pills into every README.

Standard library only. To add a language, add a line to LANGUAGES, write
`readme/README.<tag>.md` and run

    python docs/images/languages/generate.py

Each language gets four files: <tag>-<active|inactive>-<light|dark>.svg. The
bar goes between the lines `<!-- languages:start` and `<!-- languages:end -->`
of a README and links the READMEs that exist.
"""

import re
import unicodedata
from html import escape
from pathlib import Path

# Tag and the language's own name for itself, in the order of the bar: the
# language of the main README, then the order of the app's own list.
LANGUAGES = [
    ("tr", "Türkçe"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("pl", "Polski"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh-CN", "简体中文"),
    ("zh-TW", "繁體中文"),
]

# The README in the root of the repository is in this language.
MAIN = "tr"

# Pills in one row of the bar.
ROW = 7

HEIGHT = 32
PADDING = 14
FONT_SIZE = 13

FONTS = (
    "'Segoe UI Variable Text','Segoe UI',system-ui,-apple-system,BlinkMacSystemFont,"
    "'Microsoft YaHei UI','Microsoft JhengHei UI','Yu Gothic UI','Malgun Gothic',"
    "'PingFang SC','Noto Sans CJK SC','Noto Sans',sans-serif"
)

# Fill, border and text: legible on GitHub's #ffffff and #0d1117.
COLORS = {
    ("active", "light"): ("#0f6cbd", "#0f6cbd", "#ffffff"),
    ("active", "dark"): ("#1f6feb", "#4c8df6", "#ffffff"),
    ("inactive", "light"): ("#f6f8fa", "#d1d9e0", "#424a53"),
    ("inactive", "dark"): ("#161b22", "#3d444d", "#c9d1d9"),
}


def text_width(text: str) -> float:
    """An estimate, since the font is the reader's. The pill has room to spare."""
    width = 0.0
    for char in text:
        if unicodedata.east_asian_width(char) in "WF":
            width += 1.0
        elif char in " ()il":
            width += 0.33
        elif char.isupper():
            width += 0.7
        else:
            width += 0.56
    return width * FONT_SIZE


def pill(tag: str, name: str, state: str, mode: str) -> str:
    fill, border, ink = COLORS[state, mode]
    width = round(text_width(name) + 2 * PADDING)
    weight = 600 if state == "active" else 400
    label = escape(name, quote=True)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{HEIGHT}" '
        f'viewBox="0 0 {width} {HEIGHT}" role="img" aria-label="{label}" xml:lang="{tag}">'
        f"<title>{label}</title>"
        f'<rect x=".5" y=".5" width="{width - 1}" height="{HEIGHT - 1}" '
        f'rx="{(HEIGHT - 1) / 2}" fill="{fill}" stroke="{border}"/>'
        f'<text x="{width / 2:g}" y="20.5" text-anchor="middle" font-family="{FONTS}" '
        f'font-size="{FONT_SIZE}" font-weight="{weight}" fill="{ink}">{label}</text>'
        "</svg>\n"
    )


def readme(root: Path, tag: str) -> Path:
    return root / "README.md" if tag == MAIN else root / "readme" / f"README.{tag}.md"


def bar(root: Path, reader: str) -> str:
    """The bar as the README of one language shows it."""
    # Paths are relative to the README they are in.
    up = "" if reader == MAIN else "../"
    pills = []
    for tag, name in LANGUAGES:
        if not readme(root, tag).exists():
            continue
        state = "active" if tag == reader else "inactive"
        if tag == reader:
            target = "#earrust"
        elif tag == MAIN:
            target = "../README.md"
        else:
            target = f"{'readme/' if reader == MAIN else ''}README.{tag}.md"
        images = f"{up}docs/images/languages/{tag}-{state}"
        pills.append(
            f'  <a href="{target}"><picture><source media="(prefers-color-scheme: dark)" '
            f'srcset="{images}-dark.svg"><img src="{images}-light.svg" '
            f'alt="{escape(name, quote=True)}" height="32"></picture></a>'
        )
    rows = ["\n".join(pills[at : at + ROW]) for at in range(0, len(pills), ROW)]
    return '<p align="center">\n' + "\n  <br>\n".join(rows) + "\n</p>\n"


def write_bars(root: Path) -> int:
    block = re.compile(r"(<!-- languages:start[^\n]*\n).*?(<!-- languages:end -->)", re.DOTALL)
    written = 0
    for tag, _ in LANGUAGES:
        path = readme(root, tag)
        if not path.exists():
            continue
        text = path.read_bytes().decode("utf-8")
        ending = "\r\n" if "\r\n" in text else "\n"
        new = bar(root, tag).replace("\n", ending)
        changed, found = block.subn(lambda m: m.group(1) + new + m.group(2), text)
        if not found:
            raise SystemExit(f"{path}: no languages block")
        path.write_bytes(changed.encode("utf-8"))
        written += 1
    return written


def main() -> None:
    folder = Path(__file__).parent
    for tag, name in LANGUAGES:
        for state, mode in COLORS:
            path = folder / f"{tag}-{state}-{mode}.svg"
            path.write_text(pill(tag, name, state, mode), encoding="utf-8", newline="\n")
    bars = write_bars(folder.parents[2])
    print(f"{len(LANGUAGES) * len(COLORS)} files for {len(LANGUAGES)} languages, {bars} READMEs")


if __name__ == "__main__":
    main()
