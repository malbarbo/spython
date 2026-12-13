"""The types of `_spython_display`, the module of the engine that shows a world."""

from _spython_image import Image

# The kinds of event, first in the tuple that `wait_event` returns.
KEYPRESS: int
KEYDOWN: int
KEYUP: int
CLOSE: int

# The page draws an svg instead, so its module has no Printer.
class Printer:
    def show(self, image: Image) -> bool: ...

def wait_event(ms: int) -> tuple[int, str] | None: ...
def show(image: Image) -> None: ...
def close() -> None: ...
