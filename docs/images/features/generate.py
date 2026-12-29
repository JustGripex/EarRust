"""Draws the pictures of the feature table of the READMEs, next to this file.

Standard library only. Run it again after a change of the app's texts, its
languages or its version:

    python docs/images/features/generate.py

Every feature gets one animated SVG per language of the app and per light and
dark mode: <feature>-<tag>-<light|dark>.svg. They are drawings of the panel at
its real size, not screenshots. All interface texts are read from the app's
tables in crates/earrust-app/src/strings; sizes and colors are those of the
code that is named next to them, checked against captures of the demo mode.
Devices and apps are the made-up ones of the demo mode.

A picture without animation (a reader who prefers reduced motion, a static
renderer) shows its story at the moment `Picture.still`.
"""

import math
import re
from html import escape
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
APP = ROOT / "crates" / "earrust-app" / "src"

# Layout::width in flyout/layout.rs at 100 % text. The height is that of the
# output card with its list of four devices open, between two margins.
WIDTH, HEIGHT = 372, 366

# The version that the story of the update finds, and how large it is.
NEW_VERSION = "0.2.0"
NEW_SIZE = 8_290_000

# engine/demo.rs: name, symbol (components/mod.rs, glyph::for_device), volume.
SPEAKERS = ("Speakers", "USB Audio Device", "speaker", 64)
MONITOR = ("Monitor", "HDMI Audio", "monitor", 40)
HEADPHONES = ("Headphones", "Wireless Headset", "headset", 27)
DESK_MIC = ("Desk Microphone", "USB Audio Device", "speaker", 100)
OUTPUTS = [SPEAKERS, MONITOR, HEADPHONES, DESK_MIC]
CODE = "Visual Studio Code - Insiders Preview Build"


# --- The app's texts ---------------------------------------------------------


def fail(message):
    raise SystemExit(f"generate.py: {message}")


def read(path):
    try:
        return path.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"cannot read {path}: {error}")


def unescape(text):
    """The value of a Rust string literal."""
    text = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), text)
    return re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m[1], m[1]), text)


class Texts:
    """The table of one language."""

    def __init__(self, module, tag, name):
        self.tag, self.name = tag, name
        self.path = APP / "strings" / f"{module}.rs"
        pairs = re.findall(r'^\s*(\w+):\s*"((?:[^"\\]|\\.)*)",', read(self.path), re.M)
        self.table = {field: unescape(text) for field, text in pairs}

    def __call__(self, field, value=None):
        if field not in self.table:
            fail(f"no text `{field}` in {self.path}")
        text = self.table[field]
        if value is None:
            return text
        if "{}" not in text:
            fail(f"no place for a value in `{field}` in {self.path}")
        return text.replace("{}", str(value))

    def data_size(self, size):
        """Strings::data_size in strings.rs, for a megabyte and more."""
        tenths = size // (1024 * 1024 // 10)
        return self("megabytes", f"{tenths // 10}{self('decimal_mark')}{tenths % 10}")


def languages():
    """The list in `translations!` of strings.rs. Only the beginning of a line
    counts, there may be more behind the ids."""
    path = APP / "strings.rs"
    block = re.search(r"^translations! \{(.*?)^\}", read(path), re.M | re.S)
    lines = block and re.findall(
        r'^\s*(\w+):\s*"([^"]+)",\s*"([^"]+)",\s*\[', block[1], re.M
    )
    if not lines:
        fail(f"no list of languages in {path}")
    return [Texts(*line) for line in lines]


def app_version():
    path = ROOT / "Cargo.toml"
    package = re.search(r"^\[workspace\.package\](.*?)(?=^\[|\Z)", read(path), re.M | re.S)
    version = package and re.search(r'^version\s*=\s*"([^"]+)"', package[1], re.M)
    if not version:
        fail(f"no version in {path}")
    return version[1]


# --- Fonts and widths --------------------------------------------------------

# The stack of the language pills (../languages/generate.py), with the font of
# the picture's own language before those of the others: the same character
# looks different in Japanese and in Chinese.
FONTS = (
    "'Segoe UI Variable Text','Segoe UI',system-ui,-apple-system,BlinkMacSystemFont,{},"
    "'Noto Sans',sans-serif"
)
CJK_FONTS = {
    "zh-CN": "'Microsoft YaHei UI','PingFang SC','Noto Sans CJK SC'",
    "zh-TW": "'Microsoft JhengHei UI','PingFang TC','Noto Sans CJK TC'",
    "ja": "'Yu Gothic UI','Hiragino Sans','Noto Sans CJK JP'",
    "ko": "'Malgun Gothic','Apple SD Gothic Neo','Noto Sans CJK KR'",
}

# Widths of the characters of Segoe UI in hundredths of the font size, the
# wider one of the static and the variable font. For everything whose place
# depends on the length of a text; no more than an estimate elsewhere.
ADVANCES = {
    22: ",.:;·", 23: "'", 24: "l|íîïıї", 25: "ijі", 27: " I`ÍÎİ\u00a0ІЇ", 29: "!",
    30: "()[]{}", 32: "f", 34: "t", 35: "r", 36: "J", 38: "\\“”", 39: "/г", 40: '"-ґ',
    42: "*_т", 43: "sş", 45: "?з", 46: "xzх", 47: "LcçсэҐє", 48: "vГ", 49: "Fyу",
    50: "k–к", 51: "EaÈÉÊËàáâãäЕаья", 53: "TeèéêëТвелё", 54: "$0123456789SŞЗ", 55: "ßд",
    56: "PYР", 57: "ZhnuñùúûüUч", 58: "BKБВКЬбийнп", 59: "#XbdgopqòóôõöğХЯор", 60: "Rцъ",
    62: "CVÇСЭЄ", 65: "AÀÁÂÃÄА", 66: "Ч", 68: "Л", 69: "+<=>GU^~ÚÜĞф", 70: "DД", 71: "HНЪм",
    72: "Пы", 73: "wФ", 74: "…", 75: "NИЙЦж", 76: "OQÓÔÕÖО", 79: "Ы", 80: "&", 81: "ш",
    82: "%ю", 83: "щ", 87: "mЖ", 90: "MМ", 94: "W", 95: "Ш", 96: "@", 98: "Щ", 102: "Ю",
}  # fmt: skip
ADVANCE = {char: width / 100 for width, chars in ADVANCES.items() for char in chars}


def advance(char, tag):
    if char in ADVANCE:
        return ADVANCE[char]
    if "\u3041" <= char <= "\u30fe" and tag == "ja":
        # Yu Gothic UI sets the syllables narrower than the characters.
        return 0.65 if char in "ぁぃぅぇぉっゃゅょァィゥェォッャュョーくこしり" else 0.78
    return 1.0 if ord(char) > 0x2E80 else 0.6


def text_width(text, size, tag):
    return size * sum(advance(char, tag) for char in text)


def shorten(text, room, size, tag):
    """Ends a text that does not fit with an ellipsis, as the app does."""
    if text_width(text, size, tag) <= room:
        return text
    while text and text_width(text + "…", size, tag) > room:
        text = text[:-1].rstrip()
    return text + "…"


# --- Colors ------------------------------------------------------------------
#
# theme/color.rs, theme/input.rs and theme/tokens.rs. Unlike the app, which
# paints with translucent colors, the pictures get the opaque results.


def rgb(value):
    return tuple(int(value[i : i + 2], 16) / 255 for i in (1, 3, 5))


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def luminance(color):
    linear = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in color]
    return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]


def contrast(a, b):
    low, high = sorted((luminance(a), luminance(b)))
    return (high + 0.05) / (low + 0.05)


WHITE, BLACK = (1.0, 1.0, 1.0), (0.0, 0.0, 0.0)


def readable_on(background):
    return max(WHITE, BLACK, key=lambda ink: contrast(ink, background))


def ensure_contrast(color, background, minimum):
    target = readable_on(background)
    steps = (mix(color, target, step / 20) for step in range(21))
    return next((it for it in steps if contrast(it, background) >= minimum), target)


def hue(degrees, saturation=0.55, lightness=0.55):
    chroma = (1 - abs(2 * lightness - 1)) * saturation
    sector = degrees / 60
    middle = chroma * (1 - abs(sector % 2 - 1))
    parts = [(chroma, middle, 0), (middle, chroma, 0), (0, chroma, middle),
             (0, middle, chroma), (middle, 0, chroma), (chroma, 0, middle)][int(sector) % 6]  # fmt: skip
    return tuple(part + lightness - chroma / 2 for part in parts)


class Palette:
    """The colors of one look by name. On which ground a translucent color
    lies is part of the name: `chip` on a card, `chip.row` on the panel."""

    def __init__(self, dark, accent="#3e7bd6"):
        # What Windows' backdrop leaves of the panel, from the captures.
        self.surface = surface = rgb("#2d2928" if dark else "#ece9e8")
        solid = rgb("#231f1e" if dark else "#f4f0ee")
        ink = WHITE if dark else rgb("#1c1412")
        lift = 0.045 if dark else 0.72
        card, self.card_solid = mix(surface, WHITE, lift), mix(solid, WHITE, lift)
        base = rgb(accent)
        tints = [mix(base, WHITE, t) for t in (0.48, 0.68)]
        if not dark:
            tints = [mix(base, BLACK, t) for t in (0.18, 0.36, 0.55)]
        readable = (it for it in tints if contrast(it, self.card_solid) >= 4.5)
        self.accent = accent = next(readable, None) or ensure_contrast(
            tints[-1], self.card_solid, 4.5
        )
        text = rgb("#f7f3f1" if dark else "#1f1816")
        track = 0.14 if dark else 0.16
        track_solid = mix(self.card_solid, ink, track)
        hover = 0.08 if dark else 0.06
        chip = 0.06 if dark else 0.05
        self.idle = ensure_contrast(rgb("#7d7471" if dark else "#8f8580"), self.card_solid, 3)
        chip_card, chip_row = mix(card, ink, chip), mix(surface, ink, chip)
        self.colors = {
            "surface": surface,
            "outline": mix(solid, ink, 0.10 if dark else 0.12),
            "card": card,
            "card_border": mix(surface, WHITE, lift + 0.075) if dark else mix(card, ink, 0.075),
            "divider": mix(card, ink, 0.07),
            "divider.row": mix(surface, ink, 0.07),
            "text": text,
            "secondary": rgb("#c9c1be" if dark else "#574d49"),
            "muted": ensure_contrast(rgb("#aea5a2" if dark else "#736863"), self.card_solid, 4.5),
            "accent": accent,
            "accent.hover": mix(accent, BLACK if readable_on(accent) == WHITE else WHITE, 0.11),
            "on_accent": readable_on(accent),
            # `row_hover` of an app, on the panel and on the card with its list.
            "hover.row": mix(surface, ink, 0.045 if dark else 0.035),
            "hover.app": mix(card, ink, 0.045 if dark else 0.035),
            "hover": mix(card, ink, hover),
            "selection": mix(card, ink, 0.075 if dark else 0.06),
            "button_border": mix(card, ink, 0.10),
            "chip": chip_card,
            "chip_border": mix(chip_card, ink, 0.08),
            "chip.row": chip_row,
            "chip_border.row": mix(chip_row, ink, 0.08),
            "track": mix(card, ink, track),
            "track.row": mix(surface, ink, track),
            "fill": ensure_contrast(mix(track_solid, accent, 0.55), track_solid, 1.9),
            "fill_muted": mix(self.card_solid, ink, 0.30),
            "thumb": accent,
            "thumb_border": rgb("#3b3533") if dark else WHITE,
            "idle": self.idle,
            "halo": mix(card, accent, 0.35),
            "halo.row": mix(surface, accent, 0.35),
            "muted_icon": ensure_contrast(
                rgb("#ff8f80" if dark else "#b3261e"), self.card_solid, 4.5
            ),
            "switch_off": self.card_solid,
            "scrollbar": mix(card, ink, 0.28),
        }

    def bar(self, presence):
        """components/spectrum.rs, for a bar of middling height."""
        return mix(self.colors["card"], mix(self.idle, self.accent, 0.8), presence)

    def avatar(self, app):
        """Theme::avatar: fill, letter and edge of the tile of an app."""
        seed = 0x811C9DC5
        for byte in app.lower().encode():
            seed = ((seed ^ byte) * 0x01000193) & 0xFFFFFFFF
        color = hue(seed % 360)
        fill = mix(self.card_solid, color, 0.20)
        return fill, ensure_contrast(color, fill, 4.5), fill

    def __getitem__(self, name):
        kind, _, detail = name.partition(":")
        if kind == "bar":
            color = self.bar(float(detail))
        elif kind.startswith("avatar"):
            color = self.avatar(detail)[("avatar", "avatar_letter", "avatar_edge").index(kind)]
        else:
            color = self.colors[name]
        return "#" + "".join(f"{round(c * 255):02x}" for c in color)


class ContrastPalette(Palette):
    """HighContrastColors::sample in theme/input.rs, the "Night sky" theme, by
    the roles of high_contrast_colors in theme/tokens.rs."""

    def __init__(self):
        window, text, highlight, button, gray = map(
            rgb, ("#000000", "#ffffff", "#d6b4fd", "#ffee32", "#a6a6a6")
        )
        on_highlight = rgb("#2b2b2b")
        self.accent = highlight
        roles = {
            window: "surface card hover.row hover.app chip chip.row thumb_border switch_off",
            text: "outline card_border divider divider.row text secondary muted chip_border "
            "chip_border.row fill scrollbar",
            highlight: "accent accent.hover hover selection",
            on_highlight: "on_accent",
            button: "button_border thumb muted_icon",
            gray: "track track.row fill_muted idle",
        }
        self.colors = {name: color for color, names in roles.items() for name in names.split()}
        for name in ("halo", "halo.row"):
            self.colors[name] = mix(window, highlight, 0.35)

    def bar(self, presence):
        return self.accent

    def avatar(self, app):
        return self.colors["card"], self.colors["text"], self.colors["card_border"]


# --- Drawing -----------------------------------------------------------------


def num(value):
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    text = re.sub(r"^(-?)0\.", r"\1.", text)
    return "0" if text in ("", "-0", "-") else text


# Timing functions. The first is Easing::Out in motion.rs, 1 - (1 - t)^4.
OUT = (0.25, 1, 0.5, 1)
GLIDE = (0.45, 0, 0.2, 1)
LINEAR = None
JUMP = "step-end"


def eased(ease, t):
    if ease == JUMP:
        return 0.0 if t < 1 else 1.0
    if ease == LINEAR or not 0 < t < 1:
        return t
    x1, y1, x2, y2 = ease
    low, high = 0.0, 1.0
    for _ in range(30):
        s = (low + high) / 2
        x = 3 * (1 - s) ** 2 * s * x1 + 3 * (1 - s) * s * s * x2 + s**3
        low, high = (s, high) if x < t else (low, s)
    return 3 * (1 - s) ** 2 * s * y1 + 3 * (1 - s) * s * s * y2 + s**3


# How the animated properties are written in CSS and as attributes. Lengths
# such as `width` of a rect are CSS properties too.
def in_css(name, value):
    if name == "move":
        return "transform:translate({}px,{}px)".format(*map(num, value))
    return f"{name}:{num(value)}" + ("" if name == "opacity" else "px")


def as_attribute(name, value):
    if name == "move":
        return "" if value == (0, 0) else ' transform="translate({} {})"'.format(*map(num, value))
    if name == "opacity" and value == 1:
        return ""
    return f' {name}="{num(value)}"'


# The symbols of the app, drawn anew with their middle at 0,0: 15 px like
# Metrics::text_icon, the check mark 12 px and the chevrons 9.6 px.
CONE = "M-7.5-2.5h2.7L-1-5.5v11L-4.8 2.5h-2.7z"
ICONS = {
    "speaker": "M-3.5-7h7a1 1 0 0 1 1 1V6a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1V-6a1 1 0 0 1 1-1z"
    "M-2-2.7a2 2 0 1 0 4 0a2 2 0 1 0-4 0M-1.4 3.7a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0-2.8 0",
    "volume": CONE + "M1-2.6a4.4 4.4 0 0 1 0 5.2M3.2-4.4a7.4 7.4 0 0 1 0 8.8"
    "M5.3-6.2a10.4 10.4 0 0 1 0 12.4",
    "muted": CONE + "M1.8-2.6L7 2.6M7-2.6L1.8 2.6",
    "microphone": "M-2.5-4.6a2.5 2.5 0 0 1 5 0V.1a2.5 2.5 0 0 1-5 0z"
    "M-5 .3a5 5 0 0 0 10 0M0 5.3V7.6",
    "headset": "M-5.2 1.2V-1.7a5.2 5.2 0 0 1 10.4 0V1.2M-5.2-1h1.5a1 1 0 0 1 1 1V2.4a1 1 0 0 1-1 1"
    "h-1.5zM5.2-1H3.7a1 1 0 0 0-1 1V2.4a1 1 0 0 0 1 1h1.5zM-5.2 3.4v1.4a1 1 0 0 0 1 1h2.7"
    "M-1.5 5.8a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0",
    "monitor": "M-6.6-7H6.6a.5.5 0 0 1 .5.5V4a.5.5 0 0 1-.5.5H-6.6a.5.5 0 0 1-.5-.5V-6.5"
    "a.5.5 0 0 1 .5-.5zM-2.2 4.5v2.7M2.2 4.5v2.7M-4.5 7.2h9",
    "link": "M-1.3-3.6h-2.3a3.6 3.6 0 0 0 0 7.2h2.3M1.3-3.6h2.3a3.6 3.6 0 0 1 0 7.2H1.3M-3.4 0h6.8",
    "down": "M-3.8-2L0 1.9 3.8-2",
    "up": "M-3.8 2L0-1.9 3.8 2",
    "check": "M-4.6.3l2.9 2.9L4.6-3.1",
    "adjust": "M-7.5-4H.7M4.3-4h3.2M.7-4a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0"
    "M-7.5 4h3.2M-.7 4h8.2M-4.3 4a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0-3.6 0",
    "back": "M7.5 0H-7M-.4-6.6L-7 0l6.6 6.6",
    "motion": "M-2.6-7h6.2L2-2.6h3.6L-3.2 7.2l.9-5.7h-2.9z",
    "spectrum": "M-5.2-6.6H5.2a1.4 1.4 0 0 1 1.4 1.4V5.2a1.4 1.4 0 0 1-1.4 1.4H-5.2"
    "a1.4 1.4 0 0 1-1.4-1.4V-5.2a1.4 1.4 0 0 1 1.4-1.4zM-4.4 .4h2L-.9-3.1 1.1 3.2 2.5 .4h2",
    "ringer": "M-6.3 4.1H6.3L5.3 2.3V-2a5.3 5.3 0 0 0-10.6 0V2.3zM-1.9 4.3a1.9 1.9 0 0 0 3.8 0",
    "boost": "M-6.6-1.5v3l10.4 3.9V-5.4zM-3.7 2.7v1.5a2 2 0 0 0 3.9-.1M6.4-1.8v3.6",
    "startup": "M0-6.4V.1M-3.2-4.9a6.6 6.6 0 1 0 6.4 0",
    "keyboard": "M-6.1-4.5H6.1a1.4 1.4 0 0 1 1.4 1.4V3.1a1.4 1.4 0 0 1-1.4 1.4H-6.1"
    "a1.4 1.4 0 0 1-1.4-1.4V-3.1a1.4 1.4 0 0 1 1.4-1.4zM-4.6-1.7h.1M-1.6-1.7h.1M1.4-1.7h.1"
    "M4.4-1.7h.1M-3.1.4h.1M-.1.4h.1M2.9.4h.1M-2.6 2.4H2.6",
    "language": "M-7 0a7 7 0 1 0 14 0a7 7 0 1 0-14 0M-3.2 0a3.2 7 0 1 0 6.4 0a3.2 7 0 1 0-6.4 0"
    "M-6.6-2.3H6.6M-6.6 2.3H6.6",
    "update": "M-6.6-1.7A6.8 6.8 0 0 1 6.3-2.6M6.9-6.3v4.1H2.8M6.6 1.7A6.8 6.8 0 0 1-6.3 2.6"
    "M-6.9 6.3V2.2h4.1",
    "clock": "M-6.6 0a6.6 6.6 0 1 0 13.2 0a6.6 6.6 0 1 0-13.2 0M0-3.8V.3h3",
    "info": "M-6.6 0a6.6 6.6 0 1 0 13.2 0a6.6 6.6 0 1 0-13.2 0M0-.9v4.2M0-3.4v.4",
}

# Windows' arrow, with its tip at 0,0.
ARROW = "M0 0v15.6l3.7-3.5 2.4 5.6 2.5-1.1-2.4-5.5h5.1z"


class Picture:
    """Collects the elements of one SVG with the styles they need."""

    def __init__(self, texts, palettes, *, length, still, hold=0.0, start=0.0):
        self.texts, self.palettes = texts, palettes
        # Seconds of the loop, and the moment that a picture at rest shows.
        self.length, self.still = length, still
        # With several palettes: when each one is there, for the theme's story.
        self.hold, self.start = hold, start
        self.parts, self.defs = [], []
        self.paints, self.moves, self.icons = {}, {}, set()
        # Every text with the box it has to stay in, for whoever checks them:
        # text, x, room, size, anchor, weight.
        self.boxes = []

    def add(self, *parts):
        self.parts.extend(parts)

    # Classes

    def paint(self, *properties):
        """Class for colors by name, as in paint(fill="card")."""
        key = tuple(properties)
        return self.paints.setdefault(key, f"c{len(self.paints)}")

    def fill(self, name):
        return self.paint(("fill", name))

    def stroke(self, name):
        return self.paint(("stroke", name))

    def both(self, fill, stroke):
        return self.paint(("fill", fill), ("stroke", stroke))

    def moving(self, keys, length=None, still=None, delay=0.0):
        """Attributes of an element that goes through `keys`: (second, values,
        timing function until the next one). Before the first and after the
        last key it stays as it is."""
        length = length or self.length
        still = self.still if still is None else still
        if keys[0][0] > 0:
            keys = [(0, keys[0][1], LINEAR), *keys]
        if keys[-1][0] < length:
            keys = [*keys[:-1], (keys[-1][0], keys[-1][1], LINEAR), (length, keys[-1][1], LINEAR)]
        frames, last = [], None
        if any(later[0] - key[0] < length / 5000 for key, later in zip(keys, keys[1:])):
            fail(f"two moments of an animation are the same: {[key[0] for key in keys]}")
        for index, (second, values, ease) in enumerate(keys):
            body = ";".join(in_css(*item) for item in values.items())
            if ease == JUMP:
                body += ";animation-timing-function:step-end"
            elif ease and index + 1 < len(keys) and keys[index + 1][1] != values:
                body += f";animation-timing-function:cubic-bezier({','.join(map(num, ease))})"
            frames.append((num(second / length * 100) + "%", body))
        # Equal frames share their body, which most of them have.
        grouped = {}
        for at, body in frames:
            grouped.setdefault(body, []).append(at)
        css = "".join(f"{','.join(ats)}{{{body}}}" for body, ats in grouped.items())
        name = self.moves.setdefault((css, length, delay), f"a{len(self.moves)}")
        for (t0, before, ease), (t1, after, _) in zip(keys, keys[1:]):
            if t0 <= still <= t1 and t1 > t0:
                part = eased(ease, (still - t0) / (t1 - t0))
                last = {
                    key: tuple(a + (b - a) * part for a, b in zip(value, after[key]))
                    if isinstance(value, tuple)
                    else value + (after[key] - value) * part
                    for key, value in before.items()
                }
                break
        attributes = "".join(as_attribute(*item) for item in (last or keys[-1][1]).items())
        return f' class="{name}"{attributes}'

    def shown(self, *spans, rise=0.12, fall=0.12, still=None):
        """Attributes of something that is there from one second to another. A
        span that ends before it begins goes on over the end of the loop."""
        keys = []
        for begin, end in spans:
            for at, change, value in ((begin, rise, 1), (end, fall, 0)):
                if change:
                    keys.append((at, {"opacity": 1 - value}, LINEAR))
                keys.append((at + change, {"opacity": value}, JUMP if not change else LINEAR))
        keys.sort(key=lambda key: key[0])
        if keys[0][0] > 0:
            wraps = any(end < begin for begin, end in spans)
            keys.insert(0, (0, {"opacity": int(wraps)}, LINEAR))
        # What changes at once must not be on its way there before.
        for index, (at, value, _) in enumerate(keys[:-1]):
            if keys[index + 1][2] == JUMP:
                keys[index] = (at, value, JUMP)
        return self.moving(keys, still=still)

    # Elements

    def rect(self, x, y, w, h, paint, r=0.0, extra=""):
        radius = f' rx="{num(r)}"' if r else ""
        return (
            f'<rect x="{num(x)}" y="{num(y)}" width="{num(w)}" height="{num(h)}"{radius}'
            f' class="{paint}"{extra}/>'
        )

    def bordered(self, x, y, w, h, fill, border, r):
        """A box with an edge of 1 px inside of it."""
        return self.rect(x + 0.5, y + 0.5, w - 1, h - 1, self.both(fill, border), r - 0.5)

    def circle(self, x, y, r, paint, extra=""):
        return f'<circle cx="{num(x)}" cy="{num(y)}" r="{num(r)}" class="{paint}"{extra}/>'

    def icon(self, name, x, y, color, scale=1.0):
        self.icons.add(name)
        # Puts lines of 1 px into rows and columns of pixels.
        x, y = x - 0.5, y - 0.5
        size = f" scale({num(scale)})" if scale != 1 else ""
        place = f'x="{num(x)}" y="{num(y)}"'
        if size:
            place = f'transform="translate({num(x)} {num(y)}){size}"'
        return f'<use href="#{name}" {place} class="{self.stroke(color)}"/>'

    def text(self, text, x, middle, color="text", size=13, room=None, anchor="start",
             weight=400):  # fmt: skip
        """A line of text around the height `middle`, not wider than `room`."""
        tag = self.texts.tag
        if room is None:
            fail(f"no room given for the text {text!r}")
        text = shorten(text, room, size, tag)
        self.boxes.append((text, x, room, size, anchor, weight))
        # The middle of Segoe UI's lines is 0.414 em above the baseline.
        baseline = math.floor(middle + 0.414 * size)
        classes = [self.fill(color)]
        classes += {13: [], 12: ["s"]}.get(size, [f"t{round(size)}"])
        attributes = "" if anchor == "start" else f' text-anchor="{anchor}"'
        if weight != 400:
            attributes += f' font-weight="{weight}"'
        if weight == 300:
            classes.append("l")
        # The syllables of Yu Gothic UI are narrower than those of the fonts of
        # other systems, which would not fit: all of them get its length.
        if any("\u3041" <= char <= "\u30fe" for char in text):
            length = num(text_width(text, size, tag))
            attributes += f' textLength="{length}" lengthAdjust="spacingAndGlyphs"'
        # In a font that is wider than expected it must not run into things.
        clip = ""
        if anchor == "start" and text_width(text, size, tag) > 0.8 * room:
            number = len(self.defs)
            self.defs.append(
                f'<clipPath id="k{number}"><rect x="{num(x - 1)}" y="{num(baseline - 16)}"'
                f' width="{num(room + 2)}" height="22"/></clipPath>'
            )
            clip = f' clip-path="url(#k{number})"'
        return (
            f'<text x="{num(x)}" y="{num(baseline)}" class="{" ".join(classes)}"'
            f"{attributes}{clip}>{escape(text, quote=False)}</text>"
        )

    def group(self, attributes, *parts):
        return f"<g{attributes}>{''.join(parts)}</g>"

    # The pointer

    def pointer(self, *stops, clicks=()):
        """An arrow on its way over `stops`: (second of arrival, x, y). It
        appears half a second after the first one and is gone after the last."""
        keys = [(stops[0][0], {"move": stops[0][1:]}, GLIDE)]
        for (_, x, y), (second, *place) in zip(stops, stops[1:]):
            if tuple(place) != (x, y):
                way = min(0.35 + math.hypot(place[0] - x, place[1] - y) / 260, 1.0)
                before = max(second - way, keys[-1][0] + 0.01)
                keys.append((before, {"move": (x, y)}, GLIDE))
            keys.append((second, {"move": tuple(place)}, GLIDE))
        for second, x, y in clicks:
            ring = self.moving(
                [
                    (second, {"opacity": 0, "r": 3}, JUMP),
                    (second + 0.01, {"opacity": 0.55, "r": 3}, OUT),
                    (second + 0.45, {"opacity": 0, "r": 15}, LINEAR),
                ],
                still=0,
            )
            self.add(
                self.group(
                    f' class="{self.fill("accent")}" transform="translate({num(x)} {num(y)})"',
                    f"<circle{ring}/>",
                )
            )
        there = self.shown((stops[0][0], stops[-1][0] - 0.2), rise=0.25, fall=0.25, still=0)
        arrow = f'<path d="{ARROW}" fill="#fff" stroke="#111" stroke-linejoin="round"/>'
        self.add(self.group(there, self.group(self.moving(keys, still=0), arrow)))

    # The file

    def styles(self):
        fonts = CJK_FONTS.get(self.texts.tag)
        others = [names.split(",")[0] for tag, names in CJK_FONTS.items() if tag != self.texts.tag]
        stack = FONTS.format(",".join([fonts, *others] if fonts else others))
        css = [
            f"text{{font-family:{stack};font-size:13px;font-variant-numeric:tabular-nums}}",
            ".s{font-size:12px}",
        ]
        used = {round(size): size for _, _, _, size, _, _ in self.boxes if size not in (12, 13)}
        css += [f".t{name}{{font-size:{num(size)}px}}" for name, size in sorted(used.items())]
        # The large digits and the title of the settings, `display_font`.
        css.append(f".l{{font-family:'Segoe UI Variable Display','Segoe UI Light',{stack}}}")
        css.append("use{fill:none;stroke-linecap:round;stroke-linejoin:round}")
        css.append("#down,#up{stroke-width:.8}")
        for properties, name in self.paints.items():
            looks = [
                ";".join(f"{key}:{palette[color]}" for key, color in properties)
                for palette in self.palettes
            ]
            css.append(f".{name}{{{looks[0]}}}")
            if len(set(looks)) > 1:
                css.append(self.change_of_looks(name, looks))
        for (frames, length, delay), name in self.moves.items():
            late = f" {num(delay)}s" if delay else ""
            css.append(f"@keyframes {name}{{{frames}}}")
            css.append(f".{name}{{animation:{name} {num(length)}s linear{late} infinite}}")
        css.append("@media (prefers-reduced-motion:reduce){*{animation:none!important}}")
        return "".join(css)

    def change_of_looks(self, name, looks):
        """One look after the other, `hold` seconds each."""
        frames = {}
        for index, look in enumerate(looks):
            begin, end = self.hold * index, self.hold * (index + 1) - 0.2
            frames.setdefault(look, []).extend([begin / self.length, end / self.length])
        frames[looks[0]].append(1.0)
        body = "".join(
            f"{','.join(num(at * 100) + '%' for at in sorted(set(ats)))}{{{look}}}"
            for look, ats in frames.items()
        )
        return (
            f"@keyframes {name}{{{body}}}"
            f".{name}{{animation:{name} {num(self.length)}s linear infinite}}"
        )

    def svg(self, title):
        name = "EarRust" + (f" · {title}" if title else "")
        outline = (
            f'<rect x=".5" y=".5" width="{WIDTH - 1}" height="{HEIGHT - 1}" rx="7.5" fill="none"'
            f' class="{self.stroke("outline")}"/>'
        )
        ground = self.rect(0, 0, WIDTH, HEIGHT, self.fill("surface"))
        shapes = "".join(f'<path id="{it}" d="{ICONS[it]}"/>' for it in sorted(self.icons))
        frame = f'<clipPath id="p"><rect width="{WIDTH}" height="{HEIGHT}" rx="8"/></clipPath>'
        return (
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}"'
            f' viewBox="0 0 {WIDTH} {HEIGHT}" role="img" aria-label="{escape(name)}"'
            f' xml:lang="{self.texts.tag}"><title>{escape(name)}</title>'
            f"<style>{self.styles()}</style><defs>{frame}{shapes}{''.join(self.defs)}</defs>"
            f'<g clip-path="url(#p)">{ground}{"".join(self.parts)}</g>{outline}</svg>\n'
        )


# --- Sound -------------------------------------------------------------------

# Heights of the spectrum's 32 bars in px, from a capture of the made-up music
# of the demo mode (DemoFeed in engine/visualizer.rs): what stands still, and
# what the drum and the hi-hat add. The melody walks over the bars in between.
BARS_BASE = [6, 10, 12, 18, 24, 28, 26, 26, 24, 24, 24, 14, 24, 19, 22, 22,
             11, 12, 11, 10, 8, 8, 8, 8, 8, 8, 8, 8, 8, 7, 7, 5]  # fmt: skip
BARS_DRUM = [2, 8, 11, 11, 11, 12, 13, 10, 6, 2, 1] + [0] * 21
BARS_HAT = [0] * 18 + [4, 7, 9, 11, 13, 14, 15, 15, 15, 14, 12, 10, 8, 3]
MELODY = [16.2, 17.1, 18.1, 19.6, 18.1, 17.1]
# Where the chords of engine/visualizer.rs move the melody, two seconds each.
CHORDS = [0.0, -1.4, 1.1]
# Time constants of engine/bars.rs.
ATTACK, RELEASE = 0.010, 0.110


def smoothed(target, length, step=0.01):
    """One loop of a level that jumps up to its target and sinks slowly."""
    level, points = 0.0, []
    count = round(length / step)
    for index in range(2 * count + 1):
        goal = target((index % count) * step)
        level += (goal - level) * (1 - math.exp(-step / (ATTACK if goal > level else RELEASE)))
        if index >= count:
            points.append(((index - count) * step, level))
    # The same at both ends, so that the loop has no seam.
    points[-1] = (points[-1][0], points[0][1])
    return points


def fewer(points, tolerance):
    """The points that straight lines between them need to stay that close."""
    (t0, v0), (t1, v1) = points[0], points[-1]
    worst, at = 0.0, 0
    for index in range(1, len(points) - 1):
        t, v = points[index]
        error = abs(v - (v0 + (v1 - v0) * (t - t0) / (t1 - t0)))
        if error > worst:
            worst, at = error, index
    if worst <= tolerance:
        return [points[0], points[-1]]
    return fewer(points[: at + 1], tolerance)[:-1] + fewer(points[at:], tolerance)


def bar_target(index, melody_length):
    def target(time):
        beat, off_beat = time % 0.5, (time + 0.125) % 0.25
        chord = CHORDS[int(time / 2) % 3] if melody_length > 2 else 0.0
        distance = index - (MELODY[int(time * 4) % 6] + chord)
        pluck = 38 * math.exp(-((distance / 0.7) ** 2)) * math.exp(-(time % 0.25) * 3)
        steady = BARS_BASE[index] + BARS_DRUM[index] * math.exp(-beat * 5)
        return max(steady + BARS_HAT[index] * math.exp(-off_beat * 22), pluck)

    return target


def spectrum(pic, middle, melody_length=1.5, tolerance=1.6):
    """components/spectrum.rs within the output card."""
    left, pitch = 135.1, 209.9 / 32
    width = pitch * 0.56
    groups = {}
    for index in range(32):
        # `presence` there: the row fades over six bars at either end.
        t = min((min(index, 31 - index) + 1) / 7, 1)
        presence = t * t * (3 - 2 * t)
        # Only the bars that the melody reaches take longer than a beat.
        length = melody_length if 13 < index < 22 else 0.5
        points = fewer(smoothed(bar_target(index, length), length), tolerance)
        keys = [(at, {"y": -height / 2, "height": height}, LINEAR) for at, height in points]
        moving = pic.moving(keys, length=length, still=0.13)
        x = left + pitch * index + (pitch - width) / 2
        bar = f'<rect x="{num(x)}" width="{num(width)}" rx="{num(width / 2)}"{moving}/>'
        groups.setdefault(f"bar:{presence:.2f}", []).append(bar)
    parts = [
        pic.group(f' class="{pic.fill(color)}"', *bars) for color, bars in groups.items()
    ]
    return pic.group(f' transform="translate(0 {num(middle)})"', *parts)


def level(seed):
    """`beat` of engine/demo.rs over five beats, on the scale of the meters."""
    length = round(5 / (1.7 + 0.23 * seed), 2)

    def target(time):
        phase = (time / length * 5 + seed * 0.37) % 1
        accent = 0.65 + 0.35 * math.sin(math.tau * time / length + seed)
        return ((1 - phase) ** 3 * accent + 0.04) ** 0.7

    return length, smoothed(target, length)


# --- Parts of the panel ------------------------------------------------------


def slider(pic, left, right, middle, percent, *, master=False, muted=False, ground="",
           seed=None, mono=False, moves=None):  # fmt: skip
    """components/slider.rs. `moves` takes it to another value and back:
    (value, second there, second back)."""
    thumb = 20 if master else 14
    travel = right - left - thumb
    reach = thumb / 2 + travel * percent / 100
    if muted:
        rest, dot = "fill_muted", "fill_muted"
    else:
        rest, dot = "accent" if master else "fill", "thumb"
    bar = f'x="{num(left)}" y="{num(middle - 2)}" height="4" rx="2"'
    parts = [pic.rect(left, middle - 2, right - left, 4, pic.fill("track" + ground), 2)]
    filled, knob = f' width="{num(reach)}"', ""
    if moves:
        value, there, back = moves
        far = thumb / 2 + travel * value / 100
        keys = [(there, reach, far), (back, far, reach)]
        filled = pic.moving(
            [key for t, a, b in keys for key in ((t, {"width": a}, OUT), (t + 0.3, {"width": b}, LINEAR))]
        )
        knob = pic.moving(
            [
                key
                for t, a, b in keys
                for key in (
                    (t, {"move": (a - reach, 0)}, OUT),
                    (t + 0.3, {"move": (b - reach, 0)}, LINEAR),
                )
            ]
        )
    parts.append(pic.group(f' class="{pic.fill(rest)}"', f"<rect {bar}{filled}/>"))
    if seed is not None:
        # The left channel above the right one.
        length, points = level(seed)
        lit = []
        for offset, share in ((-2, 1.0), (0, 1.0 if mono else None)):
            keys = []
            for at, value in fewer(points, 0.045):
                sway = share or 0.8 + 0.2 * math.sin(math.tau * at / length)
                keys.append((at, {"width": reach * min(value * sway, 1)}, LINEAR))
            keys[-1] = (length, keys[0][1], LINEAR)
            moving = pic.moving(keys, length=length, still=length * 0.21)
            lit.append(
                f'<rect x="{num(left)}" y="{num(middle + offset)}" height="2" rx="1"{moving}/>'
            )
        parts.append(pic.group(f' class="{pic.fill("accent")}"', *lit))
    x = left + reach
    parts.append(
        pic.group(
            knob,
            pic.circle(x, middle, thumb / 2, pic.fill("thumb_border")),
            pic.circle(x, middle, thumb * 0.28, pic.fill(dot)),
        )
    )
    return "".join(parts)


def state_dot(pic, x, y, playing, ground=""):
    """components/state_dot.rs"""
    if not playing:
        return pic.circle(x, y, 3, pic.fill("idle"))
    pulse = [(0, {"opacity": 0}, (0.4, 0, 0.6, 1)), (0.9, {"opacity": 1}, (0.4, 0, 0.6, 1)),
             (1.8, {"opacity": 0}, LINEAR)]  # fmt: skip
    halo = f'<circle cx="{num(x)}" cy="{num(y)}" r="6"{pic.moving(pulse, length=1.8, still=0.7)}/>'
    return pic.group(f' class="{pic.fill("halo" + ground)}"', halo) + pic.circle(
        x, y, 3, pic.fill("accent")
    )


def avatar(pic, name, x, y, size=24):
    """components/avatar.rs around its middle; the letter stands for the icon
    that the app would load."""
    box = pic.bordered(
        x - size / 2, y - size / 2, size, size, f"avatar:{name}", f"avatar_edge:{name}", 6
    )
    letter = pic.text(
        name[0], x, y, f"avatar_letter:{name}", size * 0.48, size, "middle", weight=600
    )
    return box + letter


def device_chip(pic, symbol, x, y, lit):
    """DeviceChip in components/device_trigger.rs"""
    if lit:
        return pic.circle(x, y, 15, pic.fill("accent")) + pic.icon(symbol, x, y, "on_accent")
    return pic.circle(x, y, 14.5, pic.both("chip", "chip_border")) + pic.icon(
        symbol, x, y, "secondary"
    )


def percent(pic, value, right, middle, muted=False):
    """components/percent.rs"""
    return pic.text(f"{value}%", right, middle, "muted" if muted else "text", 13, 40.3, "end")


def app_row(pic, y, name, volume, *, playing=False, muted=False, system=False, seed=None):
    """components/app_row.rs, 46 px high from `y`."""
    label = pic.texts("system_sounds") if system else name
    parts = []
    if system:
        parts.append(pic.bordered(22, y + 11, 24, 24, "chip.row", "chip_border.row", 6))
        parts.append(pic.icon("speaker", 34, y + 23, "secondary", 0.88))
    else:
        parts.append(avatar(pic, name, 34, y + 23))
    # The dot and the place of the button for the output end the line.
    room = 201.7 - 28 - 13
    label = shorten(label, room, 13, pic.texts.tag)
    parts.append(pic.text(label, 58, y + 13, "text", 13, room))
    dot = 58 + min(text_width(label, 13, pic.texts.tag), room) + 10
    parts.append(state_dot(pic, dot, y + 13, playing, ".row"))
    parts.append(slider(pic, 58, 259.7, y + 32, volume, muted=muted, ground=".row", seed=seed))
    parts.append(percent(pic, volume, 312, y + 23, muted))
    parts.append(
        pic.icon("muted" if muted else "volume", 339, y + 23, "muted_icon" if muted else "secondary")
    )
    return "".join(parts)


def group_header(pic, y, device):
    """components/group_header.rs, 55 px high from `y`."""
    name, _, symbol, volume = device
    return "".join(
        [
            pic.rect(22, y + 8, 328, 1, pic.fill("divider.row")),
            pic.icon(symbol, 34, y + 32, "secondary"),
            pic.text(name, 58, y + 22, "secondary", 12, 201),
            slider(pic, 58, 259.7, y + 41, volume, ground=".row"),
            percent(pic, volume, 312, y + 32),
            pic.icon("volume", 339, y + 32, "secondary"),
        ]
    )


def section(pic, y, count):
    """FlyoutView::section: "Apps" and how many, 36 px high from `y`."""
    label = pic.texts("apps")
    chip = 22 + text_width(label, 12, pic.texts.tag) + 8
    middle = y + 21
    return "".join(
        [
            pic.text(label, 22, middle, "muted", 12, chip - 26),
            pic.bordered(chip, middle - 10.5, 22.5, 21, "chip.row", "chip_border.row", 10.5),
            pic.text(str(count), chip + 11.25, middle, "secondary", 12, 16, "middle"),
        ]
    )


def device_text(pic, device, direction, room=260):
    """Name and second line of the device on a card, whose row begins at 19."""
    name, adapter, *_ = device
    return pic.text(name, 66, 34, "text", 13, room) + pic.text(
        f"{pic.texts(direction)} · {adapter}", 66, 51.5, "muted", 12, room
    )


def output_controls(pic, moves=None, **bars):
    """Volume, spectrum and slider of the output card at its real place."""
    number = f'class="{pic.fill("text")} t44 l" font-weight="300"'
    unit = f'<tspan dx="4" class="{pic.fill("muted")} t16" font-weight="400">%</tspan>'
    # Together no wider than Numeral::place, 34 % of the line.
    pic.boxes.append((f"{SPEAKERS[3]}", 27, 74, 44, "start", 300))
    pic.boxes.append(("%", 85, 30, 16, "start", 400))
    parts = []
    if moves:
        # The digits count along, Numeral in components/output_card.rs.
        value, there, back = moves
        start = SPEAKERS[3]
        steps = [round(value + (start - value) * share) for share in (0.62, 0.34, 0.14)]
        spans = [(start, back + 0.18, there)]
        spans += [
            (step, there + 0.06 * index, there + 0.06 * (index + 1))
            for index, step in enumerate(steps)
        ]
        spans.append((value, there + 0.18, back))
        for step, begin, end in spans:
            shown = [(begin, end)]
            if step in steps:
                at = back + 0.06 * (2 - steps.index(step))
                shown.append((at, at + 0.06))
            seen = pic.shown(*shown, rise=0, fall=0)
            parts.append(pic.group(seen, f'<text x="27" y="112" {number}>{step}{unit}</text>'))
    else:
        parts.append(f'<text x="27" y="112" {number}>{SPEAKERS[3]}{unit}</text>')
    parts.append(spectrum(pic, 94, **bars))
    parts.append(pic.icon("volume", 34, 141, "secondary"))
    parts.append(slider(pic, 57, 345, 141, SPEAKERS[3], master=True, moves=moves))
    return "".join(parts)


def output_card(pic, **bars):
    """components/output_card.rs with its list closed, 154 px high from 12."""
    return "".join(
        [
            pic.bordered(12, 12, 348, 154, "card", "card_border", 8),
            device_chip(pic, SPEAKERS[2], 41, 42, True),
            device_text(pic, SPEAKERS, "output"),
            pic.icon("down", 341.2, 42, "secondary"),
            output_controls(pic, **bars),
        ]
    )


def input_card(pic):
    """components/input_card.rs, 92 px high from 174, while Discord records."""
    name, adapter, *_ = DESK_MIC
    return "".join(
        [
            pic.bordered(12, 174, 348, 92, "card", "card_border", 8),
            device_chip(pic, "microphone", 41, 204, True),
            pic.text(name, 66, 196, "text", 13, 220),
            pic.text(f"{pic.texts('input')} · {adapter}", 66, 213.5, "muted", 12, 220),
            state_dot(pic, 301, 204, True),
            avatar(pic, "Discord", 318, 204, 16),
            pic.icon("down", 341.2, 204, "secondary"),
            pic.icon("microphone", 34, 243, "secondary"),
            slider(pic, 57, 296.7, 243, 80, seed=0, mono=True),
            percent(pic, 80, 345, 243),
        ]
    )


def fade(pic):
    """Lets the list of apps run out at the lower edge of the picture."""
    color = pic.paint(("stop-color", "surface"))
    pic.defs.append(
        f'<linearGradient id="f" x2="0" y2="1"><stop class="{color}" stop-opacity="0"/>'
        f'<stop offset=".85" class="{color}"/></linearGradient>'
    )
    return '<rect y="334" width="372" height="32" fill="url(#f)"/>'


def highlight(pic, x, y, width, height, stops, *extra):
    """The marked entry of a list: (second, index), and from when to when."""
    keys = [(second, {"move": (0, index * height)}, JUMP) for second, index in stops]
    return pic.group(
        pic.moving(keys), pic.rect(x, y, width, height, pic.fill("selection"), 6), *extra
    )


def crossings(begin, end, first, last):
    """When a pointer on its way from one entry to another gets to each."""
    count = abs(last - first)
    step = 1 if last > first else -1
    return [
        (begin + (end - begin) * (0.3 + 0.4 * (index + 1) / count), first + step * (index + 1))
        for index in range(count)
    ]


# --- The stories -------------------------------------------------------------


def devices(texts, palette):
    """The output card opens its list, and another device becomes the default."""
    pic = Picture(texts, [palette], length=10, still=2.3)
    opened, chosen, back = 1.5, 4.0, 9.3
    rows = 192

    # The card as high as with its list; the lower part covers what is closed.
    pic.add(pic.bordered(12, 12, 348, 154 + rows, "card", "card_border", 8))
    hover = pic.shown((1.1, 2.6), still=0)
    pic.add(pic.group(hover, pic.rect(19, 19, 334, 46, pic.fill("hover"), 6)))
    for device, spans in ((SPEAKERS, (back, chosen)), (HEADPHONES, (chosen, back))):
        # The new device comes from 8 px below, `arrival` in device_trigger.rs.
        begin, end = spans
        arrival = pic.moving(
            [
                (begin - 0.01, {"move": (0, 0)}, JUMP),
                (begin, {"move": (0, 8)}, OUT),
                (begin + 0.22, {"move": (0, 0)}, LINEAR),
            ]
        )
        there = pic.shown(spans, rise=0.2, fall=0)
        pic.add(
            pic.group(
                there,
                pic.group(
                    arrival,
                    device_chip(pic, device[2], 41, 42, True),
                    device_text(pic, device, "output"),
                ),
            )
        )
    pic.add(pic.group(pic.shown((chosen, opened), rise=0, fall=0), pic.icon("down", 341.2, 42, "secondary")))
    pic.add(pic.group(pic.shown((opened, chosen), rise=0, fall=0), pic.icon("up", 341.2, 42, "secondary")))

    # components/picker_row.rs, 46 px each from 69.
    top = 69
    entries = [
        highlight(
            pic, 19, top, 334, 46,
            [(0, 0), *crossings(2.6, 3.4, 0, 2), (9.9, 0)],
            pic.icon("adjust", 335, top + 23, "secondary"),
        )
    ]  # fmt: skip
    for index, device in enumerate(OUTPUTS):
        name, adapter, symbol, volume = device
        y = top + 46 * index
        first = index == 0
        entries.append(device_chip(pic, symbol, 40, y + 23, first))
        entries.append(pic.text(name, 65, y + 15, "text", 13, 186))
        x = 65
        if device is HEADPHONES:
            badge = texts("calls")
            width = text_width(badge, 10.56, texts.tag) + 14
            entries.append(pic.bordered(x, y + 24.5, width, 16, "chip", "chip_border", 8))
            entries.append(
                pic.text(badge, x + width / 2, y + 32.3, "secondary", 10.56, width - 6, "middle")
            )
            x += width + 6
        entries.append(pic.text(adapter, x, y + 32.5, "muted", 12, 251 - x))
        if first:
            entries.append(pic.icon("check", 267.4, y + 23, "text"))
        entries.append(pic.text(f"{volume}%", 317, y + 23, "muted", 12, 33.6, "end"))
    pic.add(pic.group(pic.shown((opened, chosen), rise=0.2, fall=0.2), *entries))

    # Everything below moves down as the list unfolds.
    unfold = pic.moving(
        [
            (opened, {"move": (0, 0)}, OUT),
            (opened + 0.24, {"move": (0, rows)}, LINEAR),
            (chosen, {"move": (0, rows)}, OUT),
            (chosen + 0.24, {"move": (0, 0)}, LINEAR),
        ]
    )
    edge = "M12.5 65v92.5a8 8 0 0 0 8 8h331a8 8 0 0 0 8-8V65"
    pic.add(
        pic.group(
            unfold,
            pic.rect(0, 150, WIDTH, HEIGHT - 150, pic.fill("surface")),
            f'<path d="{edge}" class="{pic.both("card", "card_border")}"/>',
            output_controls(pic, moves=(HEADPHONES[3], chosen, back)),
            input_card(pic),
            section(pic, 266, 6),
            app_row(pic, 302, "System Sounds", 60, system=True),
            app_row(pic, 348, "Discord", 82, playing=True),
            fade(pic),
        )
    )
    pic.pointer(
        (0.4, 330, 250), (1.2, 210, 46), (2.6, 210, 46), (3.4, 190, 186), (4.3, 190, 186),
        (5.3, 330, 250), clicks=[(opened - 0.05, 210, 46), (chosen - 0.05, 190, 186)],
    )  # fmt: skip
    return pic.svg(texts("output")), pic


def routing(texts, palette):
    """The button of an app's row opens its outputs, and the app moves to the
    group of the device that is picked."""
    pic = Picture(texts, [palette], length=10, still=2.4)
    opened, chosen, back = 1.75, 4.1, 9.3
    # Rows of the list below the row of the app, components/picker_row.rs.
    top, row = -4, 78
    routes = [("follow", None, "link", 0), *OUTPUTS]
    rows = 46 * len(routes) + 8

    pic.add(section(pic, top, 6))
    pic.add(app_row(pic, 32, "System Sounds", 60, system=True))

    # The app and its list are held together by a card while that is open.
    near = pic.shown((0.95, opened + 0.2), fall=0, still=0)
    pic.add(pic.group(near, pic.rect(12, row, 348, 46, pic.fill("hover.row"), 6)))
    held = pic.shown((opened, chosen), rise=0.2, fall=0.2)
    near = pic.shown((opened, 2.6), rise=0, still=0)
    pic.add(
        pic.group(
            held,
            pic.rect(12, row, 348, 46 + rows, pic.fill("card"), 8),
            pic.group(near, pic.rect(12, row, 348, 46, pic.fill("hover.app"), 6)),
        )
    )
    moved = chosen + 0.2
    here = pic.shown((back + 0.1, moved), rise=0.2, fall=0.2)
    pic.add(pic.group(here, app_row(pic, row, "Discord", 82, playing=True, seed=1)))
    # components/route_button.rs, there only for the row under the pointer.
    lit = pic.shown((1.25, chosen))
    button = [
        pic.icon("speaker", 245.7, row + 12, "secondary", 0.8),
        pic.group(
            lit,
            pic.rect(231.7, row, 28, 24, pic.fill("hover"), 6),
            pic.icon("speaker", 245.7, row + 12, "text", 0.8),
        ),
    ]
    pic.add(pic.group(pic.shown((0.95, chosen)), *button))

    y0 = row + 46 + 4
    entries = [
        highlight(pic, 12, y0, 348, 46, [(0, 0), *crossings(2.6, 3.5, 0, 3), (9.9, 0)])
    ]
    for index, (name, detail, symbol, _) in enumerate(routes):
        y = y0 + 46 * index
        if index == 0:
            name, detail = texts("follow_default"), SPEAKERS[0]
            entries.append(pic.icon("check", 343, y + 23, "text"))
        entries.append(device_chip(pic, symbol, 33, y + 23, index == 0))
        entries.append(pic.text(name, 58, y + 15, "text", 13, 269))
        entries.append(pic.text(detail, 58, y + 32.5, "muted", 12, 269))
    pic.add(pic.group(pic.shown((opened, chosen), rise=0.2, fall=0.2), *entries))

    unfold = pic.moving(
        [
            (opened, {"move": (0, 0)}, OUT),
            (opened + 0.24, {"move": (0, rows)}, LINEAR),
            (chosen, {"move": (0, rows)}, OUT),
            (chosen + 0.24, {"move": (0, 0)}, LINEAR),
        ]
    )
    close_up = pic.moving(
        [
            (moved, {"move": (0, 0)}, OUT),
            (moved + 0.3, {"move": (0, -46)}, LINEAR),
            (back, {"move": (0, -46)}, OUT),
            (back + 0.3, {"move": (0, 0)}, LINEAR),
        ]
    )
    others = [
        pic.rect(0, 124, WIDTH, 300, pic.fill("surface")),
        app_row(pic, 124, "Microsoft Edge", 45),
        app_row(pic, 170, "Spotify", 64, playing=True, seed=3),
        app_row(pic, 216, CODE, 30, muted=True),
        group_header(pic, 262, HEADPHONES),
        app_row(pic, 317, "Steam", 50, playing=True, seed=2),
    ]
    joined = pic.shown((moved + 0.1, back - 0.2), rise=0.25, fall=0.2)
    pic.add(
        pic.group(
            unfold,
            pic.group(close_up, *others),
            pic.group(joined, app_row(pic, 317, "Discord", 82, playing=True, seed=1)),
        )
    )
    target = y0 + 46 * 3 + 24
    pic.pointer(
        (0.3, 330, 300), (1.3, 247, row + 12), (2.6, 247, row + 12), (3.5, 170, target),
        (4.4, 170, target), (5.3, 330, 220),
        clicks=[(opened - 0.05, 247, row + 12), (chosen - 0.05, 170, target)],
    )  # fmt: skip
    return pic.svg(texts("app_output", "Discord")), pic


def spectrum_story(texts, palette):
    """The output card and the meters of the apps, always in motion."""
    pic = Picture(texts, [palette], length=6, still=0)
    pic.add(output_card(pic, melody_length=6, tolerance=1.1), section(pic, 166, 6))
    apps = [("Discord", 82, 1), ("Media Player", 50, 2), ("Spotify", 64, 4)]
    for index, (name, volume, seed) in enumerate(apps):
        pic.add(app_row(pic, 202 + 46 * index, name, volume, playing=True, seed=seed))
    pic.add(app_row(pic, 340, "Microsoft Edge", 45), fade(pic))
    return pic.svg(texts("volume")), pic


def theme(texts, dark):
    """The upper part of the panel in one look after the other."""
    light_blue, dark_blue = Palette(False), Palette(True)
    dark_orange, night_sky = Palette(True, "#f7630c"), ContrastPalette()
    looks = [light_blue, dark_blue, dark_orange, night_sky]
    if dark:
        looks = [dark_blue, dark_orange, night_sky, light_blue]
    pic = Picture(texts, looks, length=10, still=0, hold=2.5)
    pic.add(output_card(pic), input_card(pic), section(pic, 266, 6))
    pic.add(app_row(pic, 302, "System Sounds", 60, system=True))
    pic.add(app_row(pic, 348, "Discord", 82, playing=True), fade(pic))
    return pic.svg(None), pic


# components/settings_page.rs: rows of 58 px with lines of 1 px between them.
# Middles of their two lines, from the top of a row.
TITLE, HINT = 20.6, 37.1


def setting(pic, y, symbol, title, hint, room=239):
    return "".join(
        [
            pic.icon(symbol, 34.5, y + 29, "secondary"),
            pic.text(title, 54, y + TITLE, "text", 13, room),
            pic.text(hint, 54, y + HINT, "muted", 12, room),
        ]
    )


def switch(pic, middle, on):
    """components/switch.rs"""
    if on:
        return pic.rect(305, middle - 10, 40, 20, pic.fill("accent"), 10) + pic.circle(
            335, middle, 6, pic.fill("on_accent")
        )
    return pic.bordered(305, middle - 10, 40, 20, "switch_off", "muted", 10) + pic.circle(
        315, middle, 6, pic.fill("secondary")
    )


def settings_header(pic):
    """Stays in place while the page below it scrolls."""
    return "".join(
        [
            pic.rect(0, 0, WIDTH, 48, pic.fill("surface")),
            pic.icon("back", 27, 24, "secondary"),
            pic.text(pic.texts("settings"), 50, 25, "text", 16, 300, weight=300),
        ]
    )


# The rows with a switch in the first card, as in components/settings_page.rs:
# symbol, text and whether it is on. The keyboard shortcut and the language
# follow below them.
SWITCHES = [
    ("motion", "animations", True),
    ("spectrum", "spectrum", True),
    ("ringer", "volume_sound", True),
    ("boost", "boost", False),
    ("startup", "autostart", False),
]
# A row and the line below it.
ROW = 59


def settings_options(pic, scrolled):
    """The first card without the language that is chosen. So many of its rows
    are scrolled out of the picture, below the header."""
    texts = pic.texts
    parts = [pic.rect(13, 48, 346, 1, pic.fill("divider"))]
    y = 49
    for symbol, name, on in SWITCHES[scrolled:]:
        parts.append(setting(pic, y, symbol, texts(name), texts(f"{name}_hint")))
        parts.append(switch(pic, y + 29, on))
        parts.append(pic.rect(13, y + 58, 346, 1, pic.fill("divider")))
        y += ROW
    # As the app comes: no shortcut is set.
    control, left = button(pic, texts("shortcut_none"), y + 29)
    room = left - 12 - 54
    parts.append(setting(pic, y, "keyboard", texts("shortcut"), texts("shortcut_hint"), room))
    parts.append(control)
    parts.append(pic.rect(13, y + 58, 346, 1, pic.fill("divider")))
    y += ROW
    parts.append(pic.icon("language", 34.5, y + 29, "secondary"))
    parts.append(pic.text(texts("language"), 54, y + TITLE, "text", 13, 260))
    return "".join(parts)


def button(pic, label, middle, *, primary=False, enabled=True, hovered=None):
    """TextButton in components/button.rs, its right end at 349. `hovered` are
    the attributes for its look under the pointer. Returns its left end too."""
    width = text_width(label, 12, pic.texts.tag) + 18
    left = 349 - width
    y = middle - 12
    parts = []
    if primary:
        ink = "on_accent"
        parts.append(pic.rect(left, y, width, 24, pic.fill("accent"), 6))
        over = "accent.hover"
    else:
        ink = "secondary" if enabled else "idle"
        parts.append(pic.bordered(left, y, width, 24, "card", "button_border", 6))
        over = "hover"
    if hovered:
        parts.append(
            pic.group(hovered, pic.rect(left, y, width, 24, pic.fill(over), 6))
        )
    parts.append(pic.text(label, left + width / 2, middle, ink, 12, width - 6, "middle"))
    return "".join(parts), left


def automatic_checks(pic, y):
    texts = pic.texts
    row = setting(pic, y, "clock", texts("check_updates"), texts("check_updates_hint"))
    return row + switch(pic, y + 29, True)


UPDATES = 234


def updates_card(pic, *faces):
    """components/update_card.rs, 119 px high from `UPDATES`, which is where it
    is with four rows of the page scrolled away."""
    return "".join(
        [
            pic.bordered(12, UPDATES, 348, 119, "card", "card_border", 8),
            pic.icon("update", 34.5, 264, "secondary"),
            *faces,
            pic.rect(13, 293, 346, 1, pic.fill("divider")),
            automatic_checks(pic, 294),
        ]
    )


def idle_face(pic, hovered=None):
    texts = pic.texts
    control, left = button(pic, texts("check_now"), 264, hovered=hovered)
    room = left - 12 - 54
    return "".join(
        [
            pic.text(texts("updates"), 54, 235 + TITLE, "text", 13, room),
            pic.text(texts("installed_version", VERSION), 54, 235 + HINT, "muted", 12, room),
            control,
        ]
    )


def settings(texts, palette, names):
    """The language row opens its list, and the README's language is chosen."""
    pic = Picture(texts, [palette], length=10, still=0)
    opened, chosen, back = 1.6, 5.0, 9.4
    # The list with Layout::PICKER_MARGIN above and below. How many
    # entries the app shows depends on the screen (open_languages_height in
    # flyout/layout.rs, at least four and a half); here it is seven.
    entries = [texts("language_system"), *names]
    height, content = 246, 34 * len(entries) + 8
    pick = 1 + names.index(texts.name)
    scrolled = 0
    if pick > 5:
        # `centered` in flyout/view/languages.rs, in whole entries.
        scrolled = min(content - height, 34 * round((4 + 34 * (pick + 0.5) - height / 2) / 34))
    # The row of the language, and the end of the card below it. The page is
    # higher than the picture: its first two rows are above it, which makes
    # room for the one of the shortcut.
    row = 49 + ROW * (len(SWITCHES) - 1)
    end = row + 58
    page = row - 49

    body = [pic.bordered(12, 38, 348, end + 1 - 38 + height, "card", "card_border", 8)]
    hover = pic.shown((1.2, 2.4))
    body.append(pic.group(hover, pic.rect(17, row + 4, 338, 50, pic.fill("hover"), 6)))
    body.append(settings_options(pic, scrolled=2))
    # Chosen at once, but back to the beginning of the story step by step.
    for value, span, rise, fall in (
        (entries[0], (back + 0.15, chosen), 0.15, 0),
        (texts.name, (chosen, back), 0, 0.15),
    ):
        seen = pic.shown(span, rise=rise, fall=fall)
        body.append(
            pic.group(seen, pic.text(value, 54, row + HINT, "muted", 12, 260))
        )
    for symbol, span in (("down", (chosen, opened)), ("up", (opened, chosen))):
        seen = pic.shown(span, rise=0, fall=0)
        body.append(pic.group(seen, pic.icon(symbol, 334.2, row + 29, "secondary")))

    # components/option_picker.rs, 34 px each, scrolled within the card.
    top = end + 4
    arrive = 4.3
    seen_at = top + 34 * pick - scrolled
    pointer_y = row + 33
    row_at = (pointer_y + page - top + scrolled) // 34
    way = [(0, 0), (3.5, row_at)]
    if row_at != pick:
        way += crossings(3.5, arrive, row_at, pick)
    listed = [highlight(pic, 17, top, 338, 34, [*way, (9.9, 0)])]
    for index, name in enumerate(entries):
        listed.append(pic.text(name, 54, top + 34 * index + 17, "text", 13, 260))
    listed.append(pic.icon("check", 334, top + 17, "text"))
    if scrolled:
        # Three turns of the wheel.
        keys = [(2.5, {"move": (0, 0)}, OUT)]
        for turn in range(1, 4):
            keys.append((2.5 + 0.28 * turn, {"move": (0, -scrolled * turn / 3)}, OUT))
        keys += [(9.8, {"move": (0, -scrolled)}, JUMP), (9.81, {"move": (0, 0)}, LINEAR)]
        listed = [pic.group(pic.moving(keys), *listed)]
    # flyout/scroll.rs: where the list is, 3 px wide at the edge of the card.
    track = height - 8
    length = track * height / content
    thumb = pic.rect(353, top, 3, length, pic.fill("scrollbar"), 1.5)
    if scrolled:
        way_down = (track - length) * scrolled / (content - height)
        thumb = pic.group(
            pic.moving([(2.5, {"move": (0, 0)}, OUT), (3.34, {"move": (0, way_down)}, LINEAR),
                        (9.8, {"move": (0, way_down)}, JUMP), (9.81, {"move": (0, 0)}, LINEAR)]),
            thumb,
        )  # fmt: skip
    pic.defs.append(
        f'<clipPath id="l"><rect x="13" y="{end}" width="346" height="{height}"/></clipPath>'
    )
    body.append(
        pic.group(
            pic.shown((opened, chosen), rise=0.2, fall=0.2),
            pic.group(' clip-path="url(#l)"', *listed),
            thumb,
        )
    )

    def slide(distance):
        return pic.moving(
            [
                (opened, {"move": (0, 0)}, OUT),
                (opened + 0.24, {"move": (0, distance)}, LINEAR),
                (chosen, {"move": (0, distance)}, OUT),
                (chosen + 0.24, {"move": (0, 0)}, LINEAR),
            ]
        )

    edge = f"M13.3 {end - 4}a8 8 0 0 0 7.2 4.5h331a8 8 0 0 0 7.2-4.5"
    body.append(
        pic.group(
            slide(height),
            pic.rect(0, end - 4, WIDTH, 200, pic.fill("surface")),
            f'<path d="{edge}" class="{pic.both("card", "card_border")}"/>',
            pic.group(
                f' transform="translate(0 {end + 1 + 8 - UPDATES})"',
                updates_card(pic, idle_face(pic)),
            ),
        )
    )
    # The page scrolls along, so that the list is in view.
    pic.add(pic.group(slide(-page), *body), settings_header(pic))
    target = seen_at - page + 18
    pic.pointer(
        (0.4, 320, 20), (1.3, 215, pointer_y), (3.5, 215, pointer_y), (arrive, 190, target),
        (5.3, 190, target), (6.2, 320, 20),
        clicks=[(opened - 0.05, 215, pointer_y), (chosen - 0.05, 190, target)],
    )  # fmt: skip
    return pic.svg(texts("settings")), pic


def update(texts, palette):
    """From "check now" to a new version that waits for a restart. Which text
    goes where: UpdateFace::new in components/update_face.rs."""
    pic = Picture(texts, [palette], length=11, still=4.0)
    check, found, load, ready, over = 1.5, 2.9, 4.7, 7.9, 10.6
    steps = [0, 8, 19, 33, 42, 57, 68, 79, 88, 97]

    def face(title, line, control, left, info=False):
        room = left - (34 if info else 0) - 12 - 54
        parts = [pic.text(title, 54, 235 + TITLE, "text", 13, room), line(room), control]
        if info:
            parts.append(pic.icon("info", left - 19, 264, "secondary"))
        return "".join(parts)

    def hint(text):
        return lambda room: pic.text(text, 54, 235 + HINT, "muted", 12, room)

    faces = []
    faces.append(
        pic.group(
            pic.shown((over + 0.15, check), rise=0.15, fall=0),
            idle_face(pic, pic.shown((1.15, check), fall=0)),
        )
    )
    control, left = button(pic, texts("check_now"), 264, enabled=False)
    faces.append(
        pic.group(
            pic.shown((check, found), rise=0, fall=0),
            face(texts("updates"), hint(texts("checking")), control, left),
        )
    )
    under = pic.shown((4.35, load), fall=0)
    control, left = button(pic, texts("download"), 264, primary=True, hovered=under)
    size = texts("download_size", texts.data_size(NEW_SIZE))
    faces.append(
        pic.group(
            pic.shown((found, load), rise=0, fall=0),
            face(texts("update_available", NEW_VERSION), hint(size), control, left, True),
        )
    )
    download_at = left

    control, left = button(pic, texts("cancel"), 264)
    moment = (ready - 0.3 - load) / (len(steps) - 1)

    def progress(room):
        # `progress` in components/update_card.rs
        middle = 235 + HINT
        parts = []
        for index, step in enumerate(steps):
            begin = load + moment * index
            end = begin + moment if step != steps[-1] else ready
            line = pic.text(texts("percent", step), 54, middle, "muted", 12, 28.8 + 6)
            parts.append(pic.group(pic.shown((begin, end), rise=0, fall=0), line))
        bar_left, bar_room = 88.8, room - 34.8
        bar = f'x="{num(bar_left)}" y="{num(middle - 2)}" height="4" rx="2"'
        keys = [
            (load + moment * index, {"width": bar_room * step / 100}, LINEAR)
            for index, step in enumerate(steps)
        ]
        parts.append(pic.rect(bar_left, middle - 2, bar_room, 4, pic.fill("track"), 2))
        parts.append(
            pic.group(f' class="{pic.fill("accent")}"', f"<rect {bar}{pic.moving(keys)}/>")
        )
        return "".join(parts)

    faces.append(
        pic.group(
            pic.shown((load, ready), rise=0, fall=0),
            face(texts("downloading", NEW_VERSION), progress, control, left),
        )
    )
    control, left = button(pic, texts("restart"), 264, primary=True)
    faces.append(
        pic.group(
            pic.shown((ready, over), rise=0, fall=0.15),
            face(texts("update_ready", NEW_VERSION), hint(texts("restart_hint")), control, left, True),
        )
    )

    # The page is higher than the picture, which is about its second card. So the
    # first four rows are above it, and the first card begins below the header.
    pic.add(pic.bordered(12, 38, 348, 188, "card", "card_border", 8), settings_header(pic))
    pic.add(settings_options(pic, scrolled=4), pic.icon("down", 334.2, 196, "secondary"))
    pic.add(pic.text(texts("language_system"), 54, 167 + HINT, "muted", 12, 260))
    pic.add(updates_card(pic, *faces))
    first, second = 322, (download_at + 349) / 2 + 8
    pic.pointer(
        (0.3, 250, 330), (1.2, first, 268), (3.7, first, 268), (4.4, second, 269),
        (5.0, second, 269), (5.9, 250, 330),
        clicks=[(check - 0.05, first, 268), (load - 0.05, second, 269)],
    )  # fmt: skip
    return pic.svg(texts("updates")), pic


FEATURES = ("devices", "routing", "spectrum", "theme", "settings", "update")
VERSION = app_version()


def draw(feature, texts, mode, names):
    """The SVG of a picture, and the picture with its text boxes."""
    palette = Palette(mode == "dark")
    match feature:
        case "devices":
            return devices(texts, palette)
        case "routing":
            return routing(texts, palette)
        case "spectrum":
            return spectrum_story(texts, palette)
        case "theme":
            return theme(texts, mode == "dark")
        case "settings":
            return settings(texts, palette, names)
        case "update":
            return update(texts, palette)


def main():
    tables = languages()
    names = [texts.name for texts in tables]
    sizes = []
    for feature in FEATURES:
        for texts in tables:
            for mode in ("light", "dark"):
                svg, _ = draw(feature, texts, mode, names)
                data = svg.encode("utf-8")
                (HERE / f"{feature}-{texts.tag}-{mode}.svg").write_bytes(data)
                sizes.append(len(data))
    print(
        f"{len(sizes)} files for {len(FEATURES)} features and {len(tables)} languages,"
        f" {sum(sizes) / 1e6:.2f} MB, the largest {max(sizes) / 1e3:.1f} KB"
    )


if __name__ == "__main__":
    main()
