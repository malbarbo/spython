from enum import Enum

import _spython_image as _native
from _spython_image import Font as Font


class FontStyle(Enum):
    NORMAL = _native.FONTSTYLE_NORMAL
    ITALIC = _native.FONTSTYLE_ITALIC
    SLANT = _native.FONTSTYLE_SLANT


class FontWeight(Enum):
    LIGHT = _native.FONTWEIGHT_LIGHT
    REGULAR = _native.FONTWEIGHT_REGULAR
    BOLD = _native.FONTWEIGHT_BOLD


# Module-level shorthands so users can write `style=ITALIC` instead of
# `style=FontStyle.ITALIC`.
NORMAL: FontStyle = FontStyle.NORMAL
ITALIC: FontStyle = FontStyle.ITALIC
SLANT: FontStyle = FontStyle.SLANT
LIGHT: FontWeight = FontWeight.LIGHT
REGULAR: FontWeight = FontWeight.REGULAR
BOLD: FontWeight = FontWeight.BOLD
