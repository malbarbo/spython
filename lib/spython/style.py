from collections.abc import Sequence as _Sequence
from enum import Enum

import _spython_image as _native
from _spython_image import Style as Style

from spython.color import Color as _Color


class LineCap(Enum):
    BUTT = _native.LINECAP_BUTT
    ROUND = _native.LINECAP_ROUND
    SQUARE = _native.LINECAP_SQUARE


class LineJoin(Enum):
    MITER = _native.LINEJOIN_MITER
    ROUND = _native.LINEJOIN_ROUND
    BEVEL = _native.LINEJOIN_BEVEL


class FillRule(Enum):
    NONZERO = _native.FILLRULE_NONZERO
    EVENODD = _native.FILLRULE_EVENODD


# Public API

none: Style = _native.join([])


def join(*styles: Style) -> Style:
    return _native.join(styles)


def fill(
    c: _Color, *, opacity: int | float | None = None, rule: FillRule | None = None
) -> Style:
    return _native.fill(c, opacity, rule)


def stroke(
    c: _Color,
    *,
    width: int | float | None = None,
    opacity: int | float | None = None,
    dash_array: _Sequence[int | float] | None = None,
    linecap: LineCap | None = None,
    linejoin: LineJoin | None = None,
) -> Style:
    return _native.stroke(
        c,
        width,
        opacity,
        dash_array,
        linecap,
        linejoin,
    )
