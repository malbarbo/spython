from re import Match
from typing import Annotated

# The body assigns a `str` to `s`.
def _replace_charref(s: Annotated[Match[str], "binds"]) -> str: ...
