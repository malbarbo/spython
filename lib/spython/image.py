from collections.abc import Callable as _Callable, Sequence as _Sequence
from dataclasses import dataclass as _dataclass
from enum import Enum as _Enum
from typing import TYPE_CHECKING as _TYPE_CHECKING, Never as _Never

import _spython_image as _native  # type: ignore[import-not-found]

# A program can take the colors, the fonts and the styles from
# spython.image too: `X as X` says that a name is exported.
from spython.color import *
from spython.color import Color as _Color, black as _black
from spython.font import Font as Font, FontStyle as FontStyle, FontWeight as FontWeight
from spython.style import (
    FillRule as FillRule,
    LineCap as LineCap,
    LineJoin as LineJoin,
    Style as Style,
    fill as fill,
    join as join,
    none as none,
    stroke as stroke,
)


class XPlace(_Enum):
    LEFT = _native.XPLACE_LEFT
    CENTER = _native.XPLACE_CENTER
    RIGHT = _native.XPLACE_RIGHT


class YPlace(_Enum):
    TOP = _native.YPLACE_TOP
    MIDDLE = _native.YPLACE_MIDDLE
    BOTTOM = _native.YPLACE_BOTTOM


# Alignment shorthands so users can write `LEFT` instead of `XPlace.LEFT`.
LEFT: XPlace = XPlace.LEFT
CENTER: XPlace = XPlace.CENTER
RIGHT: XPlace = XPlace.RIGHT
TOP: YPlace = YPlace.TOP
MIDDLE: YPlace = YPlace.MIDDLE
BOTTOM: YPlace = YPlace.BOTTOM


# **************************
# * Point
# **************************


@_dataclass
class Point:
    x: int | float
    y: int | float

    def __post_init__(self) -> None:
        self.x = float(self.x)
        self.y = float(self.y)


# **************************
# * Image
# **************************

# The classes live in `_spython_image`, which ty cannot read, so ty reads
# these declarations instead.
if _TYPE_CHECKING:

    class Image:
        # No value fits `_Never`, so the checker rejects any call to Image.
        def __init__(self, _: _Never) -> None: ...

    class _PathCmd:
        pass

else:
    Image = _native.Image
    _PathCmd = _native._PathCmd


empty: Image = _native.empty()


# **************************
# * PathCmd
# **************************


def move_to(x: int | float, y: int | float) -> _PathCmd:
    return _native.move_to(x, y)


def line_to(x: int | float, y: int | float) -> _PathCmd:
    return _native.line_to(x, y)


def quad_to(
    cx: int | float, cy: int | float, x: int | float, y: int | float
) -> _PathCmd:
    return _native.quad_to(cx, cy, x, y)


def cubic_to(
    c1x: int | float,
    c1y: int | float,
    c2x: int | float,
    c2y: int | float,
    x: int | float,
    y: int | float,
) -> _PathCmd:
    return _native.cubic_to(c1x, c1y, c2x, c2y, x, y)


def arc_to(
    rx: int | float,
    ry: int | float,
    rotation: int | float,
    large_arc: bool,
    sweep: bool,
    x: int | float,
    y: int | float,
) -> _PathCmd:
    return _native.arc_to(rx, ry, rotation, large_arc, sweep, (x, y))


def path(commands: _Sequence[_PathCmd], closed: bool, *style_args: Style) -> Image:
    return _native.path(commands, closed, join(*style_args))


# **************************
# * Measurement
# **************************


def width(img: Image) -> float:
    return _native.width(img)


def height(img: Image) -> float:
    return _native.height(img)


def dimension(img: Image) -> tuple[float, float]:
    return (_native.width(img), _native.height(img))


def center(img: Image) -> Point:
    x, y = _native.center(img)
    return Point(x, y)


# **************************
# * Basic images
# **************************


def rectangle(w: int | float, h: int | float, *style_args: Style) -> Image:
    return _native.rectangle(w, h, join(*style_args))


def square(side: int | float, *style_args: Style) -> Image:
    return _native.square(side, join(*style_args))


def ellipse(w: int | float, h: int | float, *style_args: Style) -> Image:
    return _native.ellipse(w, h, join(*style_args))


def circle(radius: int | float, *style_args: Style) -> Image:
    return _native.circle(radius, join(*style_args))


def line(x: int | float, y: int | float, *style_args: Style) -> Image:
    return _native.line(x, y, join(*style_args))


# **************************
# * Polygons
# **************************


def triangle(side: int | float, *style_args: Style) -> Image:
    return _native.triangle(side, join(*style_args))


def right_triangle(side1: int | float, side2: int | float, *style_args: Style) -> Image:
    return _native.right_triangle(side1, side2, join(*style_args))


def isosceles_triangle(
    side_length: int | float, angle: int | float, *style_args: Style
) -> Image:
    return _native.isosceles_triangle(side_length, angle, join(*style_args))


def triangle_sss(
    side_a: int | float, side_b: int | float, side_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_sss(side_a, side_b, side_c, join(*style_args))


def triangle_sas(
    side_a: int | float, angle_b: int | float, side_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_sas(side_a, angle_b, side_c, join(*style_args))


def triangle_ssa(
    side_a: int | float, side_b: int | float, angle_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_ssa(side_a, side_b, angle_c, join(*style_args))


def triangle_aas(
    angle_a: int | float, angle_b: int | float, side_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_aas(angle_a, angle_b, side_c, join(*style_args))


def triangle_ass(
    angle_a: int | float, side_b: int | float, side_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_ass(angle_a, side_b, side_c, join(*style_args))


def triangle_asa(
    angle_a: int | float, side_b: int | float, angle_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_asa(angle_a, side_b, angle_c, join(*style_args))


def triangle_saa(
    side_a: int | float, angle_b: int | float, angle_c: int | float, *style_args: Style
) -> Image:
    return _native.triangle_saa(side_a, angle_b, angle_c, join(*style_args))


def rhombus(side_length: int | float, angle: int | float, *style_args: Style) -> Image:
    return _native.rhombus(side_length, angle, join(*style_args))


def regular_polygon(
    side_length: int | float, side_count: int, *style_args: Style
) -> Image:
    return _native.regular_polygon(side_length, side_count, join(*style_args))


def polygon(
    points: _Sequence[Point | tuple[int | float, int | float]], *style_args: Style
) -> Image:
    return _native.polygon(points, join(*style_args))


def star_polygon(
    side_length: int | float, side_count: int, step_count: int, *style_args: Style
) -> Image:
    return _native.star_polygon(side_length, side_count, step_count, join(*style_args))


def star(side_length: int | float, *style_args: Style) -> Image:
    return _native.star(side_length, join(*style_args))


def radial_star(
    point_count: int,
    inner_radius: int | float,
    outer_radius: int | float,
    *style_args: Style,
) -> Image:
    return _native.radial_star(
        point_count, inner_radius, outer_radius, join(*style_args)
    )


def pulled_regular_polygon(
    side_length: int | float,
    side_count: int,
    pull: int | float,
    angle: int | float,
    *style_args: Style,
) -> Image:
    return _native.pulled_regular_polygon(
        side_length, side_count, pull, angle, join(*style_args)
    )


# **************************
# * Wedge
# **************************


def wedge(radius: int | float, angle: int | float, *style_args: Style) -> Image:
    return _native.wedge(radius, angle, join(*style_args))


# **************************
# * Text
# **************************


def text(
    txt: str,
    *style_args: Style,
    size: int | float | None = None,
    font: Font | None = None,
) -> Image:
    return _native.text(txt, font, size, join(*style_args))


# **************************
# * Bitmap
# **************************


def bitmap_data_uri(data_uri: str) -> Image:
    return _native.bitmap_data_uri(data_uri)


# **************************
# * Transformations
# **************************


def rotate(img: Image, angle: int | float) -> Image:
    return _native.rotate(img, angle)


def scale(img: Image, factor: int | float) -> Image:
    return _native.scale(img, factor)


def scale_xy(img: Image, x_factor: int | float, y_factor: int | float) -> Image:
    return _native.scale_xy(img, x_factor, y_factor)


def flip_horizontal(img: Image) -> Image:
    return _native.flip_horizontal(img)


def flip_vertical(img: Image) -> Image:
    return _native.flip_vertical(img)


def frame(img: Image) -> Image:
    return _native.frame(img, _black)


def color_frame(img: Image, color: _Color) -> Image:
    return _native.frame(img, color)


def crop(
    img: Image, x: int | float, y: int | float, w: int | float, h: int | float
) -> Image:
    return _native.crop(img, x, y, w, h)


def crop_align(
    img: Image, x_place: XPlace, y_place: YPlace, cw: int | float, ch: int | float
) -> Image:
    return _native.crop_align(img, x_place, y_place, cw, ch)


# **************************
# * Overlaying
# **************************


def combine(images: _Sequence[Image], op: _Callable[[Image, Image], Image]) -> Image:
    result: Image = empty
    for img in images:
        result = op(result, img)
    return result


def above(i1: Image, i2: Image, *images: Image, x_place: XPlace = CENTER) -> Image:
    return _native.above([i1, i2, *images], x_place)


def beside(i1: Image, i2: Image, *images: Image, y_place: YPlace = MIDDLE) -> Image:
    return _native.beside([i1, i2, *images], y_place)


def overlay(
    i1: Image,
    i2: Image,
    *images: Image,
    x_offset: int | float = 0.0,
    y_offset: int | float = 0.0,
    x_place: XPlace = CENTER,
    y_place: YPlace = MIDDLE,
) -> Image:
    return _native.overlay([i1, i2, *images], x_offset, y_offset, x_place, y_place)


def overlay_xy(top: Image, x: int | float, y: int | float, bottom: Image) -> Image:
    return _native.overlay_xy(top, x, y, bottom)


def underlay(
    i1: Image,
    i2: Image,
    *images: Image,
    x_offset: int | float = 0.0,
    y_offset: int | float = 0.0,
    x_place: XPlace = CENTER,
    y_place: YPlace = MIDDLE,
) -> Image:
    return _native.underlay([i1, i2, *images], x_offset, y_offset, x_place, y_place)


def underlay_xy(bottom: Image, x: int | float, y: int | float, top: Image) -> Image:
    return _native.underlay_xy(bottom, x, y, top)


# **************************
# * Placing
# **************************


def empty_scene(w: int | float, h: int | float) -> Image:
    return _native.empty_scene(w, h, _black)


def empty_scene_color(w: int | float, h: int | float, color: _Color) -> Image:
    return _native.empty_scene(w, h, color)


def place_image(
    scene: Image,
    x: int | float,
    y: int | float,
    img: Image,
    *,
    x_place: XPlace = CENTER,
    y_place: YPlace = MIDDLE,
) -> Image:
    return _native.place_image(scene, x, y, img, x_place, y_place)


def place_images(
    scene: Image,
    positions: _Sequence[Point | tuple[int | float, int | float]],
    images: _Sequence[Image],
    *,
    x_place: XPlace = CENTER,
    y_place: YPlace = MIDDLE,
) -> Image:
    return _native.place_images(scene, positions, images, x_place, y_place)


def place_line(
    scene: Image,
    x1: int | float,
    y1: int | float,
    x2: int | float,
    y2: int | float,
    *style_args: Style,
) -> Image:
    return _native.place_line(scene, x1, y1, x2, y2, join(*style_args))


def place_polygon(
    scene: Image,
    points: _Sequence[Point | tuple[int | float, int | float]],
    *style_args: Style,
) -> Image:
    return _native.place_polygon(scene, points, join(*style_args))


def place_curve(
    scene: Image,
    x1: int | float,
    y1: int | float,
    angle1: int | float,
    pull1: int | float,
    x2: int | float,
    y2: int | float,
    angle2: int | float,
    pull2: int | float,
    *style_args: Style,
) -> Image:
    return _native.place_curve(
        scene,
        (x1, y1, angle1, pull1),
        (x2, y2, angle2, pull2),
        join(*style_args),
    )


def place_wedge(
    scene: Image,
    x: int | float,
    y: int | float,
    radius: int | float,
    angle: int | float,
    *style_args: Style,
) -> Image:
    return _native.place_wedge(scene, x, y, radius, angle, join(*style_args))


def put_image(scene: Image, x: int | float, y: int | float, img: Image) -> Image:
    return _native.put_image(scene, x, y, img)


# **************************
# * Adding
# **************************


def add_line(
    img: Image,
    x1: int | float,
    y1: int | float,
    x2: int | float,
    y2: int | float,
    *style_args: Style,
) -> Image:
    return _native.add_line(img, x1, y1, x2, y2, join(*style_args))


def add_polygon(
    img: Image,
    points: _Sequence[Point | tuple[int | float, int | float]],
    *style_args: Style,
) -> Image:
    return _native.add_polygon(img, points, join(*style_args))


def add_curve(
    img: Image,
    x1: int | float,
    y1: int | float,
    angle1: int | float,
    pull1: int | float,
    x2: int | float,
    y2: int | float,
    angle2: int | float,
    pull2: int | float,
    *style_args: Style,
) -> Image:
    return _native.add_curve(
        img,
        (x1, y1, angle1, pull1),
        (x2, y2, angle2, pull2),
        join(*style_args),
    )


def add_solid_curve(
    img: Image,
    x1: int | float,
    y1: int | float,
    angle1: int | float,
    pull1: int | float,
    x2: int | float,
    y2: int | float,
    angle2: int | float,
    pull2: int | float,
    *style_args: Style,
) -> Image:
    return _native.add_solid_curve(
        img,
        (x1, y1, angle1, pull1),
        (x2, y2, angle2, pull2),
        join(*style_args),
    )


def add_wedge(
    img: Image,
    x: int | float,
    y: int | float,
    radius: int | float,
    angle: int | float,
    *style_args: Style,
) -> Image:
    return _native.add_wedge(img, x, y, radius, angle, join(*style_args))


# **************************
# * SVG
# **************************


def to_svg(img: Image, number: int | None = None) -> str:
    return _native.to_svg(img, number)


def _to_repl_svg(img: Image) -> str:
    return _native.to_repl_svg(img)
