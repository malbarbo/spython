"""The types of `_spython_image`, the module of the engine that draws the images.

The functions of `spython.image` give the types that a program sees, so this
stub types the classes and leaves the rest of the module to `__getattr__`.
"""

from typing import Any, Never

from spython.font import FontStyle, FontWeight

class Color:
    def __init__(self, r: int, g: int, b: int, a: int | float = 1.0) -> None: ...
    @property
    def r(self) -> int: ...
    @property
    def g(self) -> int: ...
    @property
    def b(self) -> int: ...
    @property
    def a(self) -> float: ...

class Font:
    def __init__(
        self,
        *,
        family: str = "sans-serif",
        size: int | float = 14.0,
        style: FontStyle = FontStyle.NORMAL,
        weight: FontWeight = FontWeight.REGULAR,
        underline: bool = False,
    ) -> None: ...
    @property
    def family(self) -> str: ...
    @property
    def size(self) -> float: ...
    @property
    def style(self) -> FontStyle: ...
    @property
    def weight(self) -> FontWeight: ...
    @property
    def underline(self) -> bool: ...

class Style:
    # No value fits `Never`, so the checker rejects any call to Style.
    def __init__(self, _: Never) -> None: ...

class Image:
    # No value fits `Never`, so the checker rejects any call to Image.
    def __init__(self, _: Never) -> None: ...

class _PathCmd: ...

def __getattr__(name: str) -> Any: ...
