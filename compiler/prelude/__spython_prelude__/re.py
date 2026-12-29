"""The module `re`: `re/__init__.py` of CPython 3.13.5 for patterns of `str`, with the `Pattern`
and the `Match` of `_sre/sre.c` over the engine of `re_engine.py`.

`Pattern` and `Match` take the type of the text as a parameter, whose default is `str`, so that
`re.Match` alone is `re.Match[str]`. The fields hold `str`s, because the compiler gives a type
variable of the prelude a uniform value."""

from enum import IntFlag, global_enum

# The checker of spython takes `Callable` and `Iterator` from `typing` alone.
from typing import Callable, Iterator, Literal, overload

from __spython_prelude__.big import (
    BigInt,
    Integer,
    bit_and,
    floor_divide,
)
from __spython_prelude__.builtins import hex
from __spython_prelude__.integer import plus, same_int, times
from __spython_prelude__.intrinsics import (
    I32,
    Array,
    array_get,
    as_int,
    exact,
    i32_int,
    stop,
    stop_unsupported,
    unset,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.re_compiler import Compiled, compile as compile_code
from __spython_prelude__.re_constants import (
    SRE_FLAG_ASCII,
    SRE_FLAG_DEBUG,
    SRE_FLAG_DOTALL,
    SRE_FLAG_IGNORECASE,
    SRE_FLAG_LOCALE,
    SRE_FLAG_MULTILINE,
    SRE_FLAG_UNICODE,
    SRE_FLAG_VERBOSE,
    PatternError,
)
from __spython_prelude__.re_engine import (
    State,
    match as match_state,
    reset,
    search as search_state,
    span,
    spans,
)
from __spython_prelude__.re_parser import parse_template
from __spython_prelude__.sizes import bound, c_int, size


@global_enum
class RegexFlag(IntFlag):
    """The flags of a pattern, with the values of `SRE_FLAG_*` as literals, the values that the
    compiler takes for a member. The class of CPython also has `__str__ = object.__str__` and
    `_numeric_repr_ = hex`, which the compiler reads from `global_enum`. A member has the `repr`
    `re.IGNORECASE`, a `str` that is its `repr`, and a pseudo-member writes in hex the bits of no
    member."""

    NOFLAG = 0
    ASCII = 256
    A = 256
    IGNORECASE = 2
    I = 2
    LOCALE = 4
    L = 4
    UNICODE = 32
    U = 32
    MULTILINE = 8
    M = 8
    DOTALL = 16
    S = 16
    VERBOSE = 64
    X = 64
    DEBUG = 128


NOFLAG = RegexFlag.NOFLAG
ASCII = RegexFlag.ASCII
A = RegexFlag.A
IGNORECASE = RegexFlag.IGNORECASE
I = RegexFlag.I
LOCALE = RegexFlag.LOCALE
L = RegexFlag.L
UNICODE = RegexFlag.UNICODE
U = RegexFlag.U
MULTILINE = RegexFlag.MULTILINE
M = RegexFlag.M
DOTALL = RegexFlag.DOTALL
S = RegexFlag.S
VERBOSE = RegexFlag.VERBOSE
X = RegexFlag.X
DEBUG = RegexFlag.DEBUG


def match(
    pattern: str | Pattern[str], string: str, flags: Integer = 0
) -> Match[str] | None:
    """Try to apply the pattern at the start of the string, returning a Match object, or None if
    no match was found."""
    return _compile(pattern, flags).match(string)


def fullmatch(
    pattern: str | Pattern[str], string: str, flags: Integer = 0
) -> Match[str] | None:
    """Try to apply the pattern to all of the string, returning a Match object, or None if no
    match was found."""
    return _compile(pattern, flags).fullmatch(string)


def search(
    pattern: str | Pattern[str], string: str, flags: Integer = 0
) -> Match[str] | None:
    """Scan through string looking for a match to the pattern, returning a Match object, or None
    if no match was found."""
    return _compile(pattern, flags).search(string)


def sub(
    pattern: str | Pattern[str],
    repl: str | Callable[[Match[str]], str],
    string: str,
    *,
    count: Integer = 0,
    flags: Integer = 0,
) -> str:
    """Return the string obtained by replacing the leftmost non-overlapping occurrences of the
    pattern in string by the replacement repl. repl can be either a string or a callable; if a
    string, backslash escapes in it are processed. If it is a callable, it's passed the Match
    object and must return a replacement string to be used."""
    return _compile(pattern, flags).sub(repl, string, count)


def subn(
    pattern: str | Pattern[str],
    repl: str | Callable[[Match[str]], str],
    string: str,
    *,
    count: Integer = 0,
    flags: Integer = 0,
) -> tuple[str, int]:
    """Return a 2-tuple containing (new_string, number). new_string is the string obtained by
    replacing the leftmost non-overlapping occurrences of the pattern in the source string by the
    replacement repl. number is the number of substitutions that were made. repl can be either a
    string or a callable; if a string, backslash escapes in it are processed. If it is a
    callable, it's passed the Match object and must return a replacement string to be used."""
    return _compile(pattern, flags).subn(repl, string, count)


def split(
    pattern: str | Pattern[str],
    string: str,
    *,
    maxsplit: Integer = 0,
    flags: Integer = 0,
) -> list[str | None]:
    """Split the source string by the occurrences of the pattern, returning a list containing the
    resulting substrings. If capturing parentheses are used in pattern, then the text of all
    groups in the pattern are also returned as part of the resulting list. If maxsplit is nonzero,
    at most maxsplit splits occur, and the remainder of the string is returned as the final
    element of the list."""
    return _compile(pattern, flags).split(string, maxsplit)


def findall(pattern: str | Pattern[str], string: str, flags: Integer = 0) -> list[str]:
    """Return a list of all non-overlapping matches in the string.

    If one or more capturing groups are present in the pattern, return a list of groups; this will
    be a list of tuples if the pattern has more than one group.

    Empty matches are included in the result."""
    return _compile(pattern, flags).findall(string)


def finditer(
    pattern: str | Pattern[str], string: str, flags: Integer = 0
) -> Iterator[Match[str]]:
    """Return an iterator over all non-overlapping matches in the string. For each match, the
    iterator returns a Match object.

    Empty matches are included in the result."""
    return _compile(pattern, flags).finditer(string)


def purge() -> None:
    "Clear the regular expression caches"
    _cache.clear()
    _cache2.clear()


# The keys of `_special_chars_map` of CPython, whose characters `escape` writes after a backslash.
_special_chars = "()[]{}?*+-|^$\\.&~# \t\n\r\v\f"


def escape(pattern: str) -> str:
    """Escape special characters in a string."""
    parts: list[str] = []
    for c in pattern:
        if c in _special_chars:
            parts.append("\\")
        parts.append(c)
    return "".join(parts)


def compile(pattern: str | Pattern[str], flags: Integer = 0) -> Pattern[str]:
    "Compile a regular expression pattern, returning a Pattern object."
    return _compile(pattern, flags)


# The keys are the text and the flags, in the two parts that a pattern keeps, without the type of
# the pattern of CPython, since a pattern is always a `str`.
_cache: dict[tuple[str, int, int], Pattern[str]] = {}  # LRU
_cache2: dict[tuple[str, int, int], Pattern[str]] = {}  # FIFO
_MAXCACHE = 512
_MAXCACHE2 = 256


def _low_flags(flags: Integer) -> int:
    """The low 15 bits of `flags`, which have all the flags that `re` knows."""
    return as_int(bit_and(flags, 32767))


def _high_flags(flags: Integer) -> int:
    """The bits of `flags` above the ones of `_low_flags`, or a limit of 31 bits for flags outside
    the `int` of C, which no pattern has."""
    return bound(floor_divide(flags, 32768))


def _compile(pattern: str | Pattern[str], flags: Integer) -> Pattern[str]:
    # internal: compile pattern
    # A pattern never enters the caches, so the lookups that CPython makes before this test find
    # nothing.
    if isinstance(pattern, Pattern):
        if isinstance(flags, BigInt) or as_int(flags) != 0:
            raise ValueError("cannot process flags argument with a compiled pattern")
        return pattern
    key = (pattern, _low_flags(flags), _high_flags(flags))
    found = _cache2.get(key)
    if found is not None:
        return found

    # Item in _cache should be moved to the end if found.
    p = _cache.pop(key, None)
    if p is None:
        p = Pattern(pattern, flags)
        if len(_cache) >= _MAXCACHE:
            # Drop the least recently used item.
            for oldest in _cache:
                del _cache[oldest]
                break
    # Append to the end.
    _cache[key] = p

    if len(_cache2) >= _MAXCACHE2:
        # Drop the oldest item.
        for oldest in _cache2:
            del _cache2[oldest]
            break
    _cache2[key] = p
    return p


def _compile_template(pattern: Pattern[str], repl: str) -> list[str | int]:
    # internal: compile replacement pattern
    # The cache lives in the pattern, which has no `hash` for the `lru_cache` of CPython. It
    # keeps at most 128 templates, the `maxsize` of that `lru_cache`.
    templates = pattern._templates
    template = templates.get(repl)
    if template is not None:
        return template
    try:
        template = parse_template(repl, pattern._groups, pattern._groupindex)
    except PatternError as e:
        e.parsed = True
        raise
    if len(templates) >= 128:
        templates.clear()
    templates[repl] = template
    return template


def _expand(template: list[str | int], match: Match[str]) -> str:
    """`expand_template` of `sre.c`."""
    parts: list[str] = []
    _expand_into(parts, template, match)
    return "".join(parts)


def _expand_into(
    parts: list[str], template: list[str | int], match: Match[str]
) -> None:
    """Appends to `parts` the literals of `template` with the text of each group in place of its
    number, and nothing for a group without a match."""
    for item in template:
        if isinstance(item, int):
            group = match._slice(item)
            if group is not None:
                parts.append(group)
        else:
            parts.append(item)


def _search_next(state: State) -> bool:
    """The search of a loop of `sre.c`, from the end of the last match. Returns `True` if it
    found a match, `False` otherwise."""
    reset(state)
    state.ptr = state.start
    return search_state(state)


def _advance(state: State) -> None:
    """Starts the next search at the end of the match. After an empty match, the next match has
    to move past this position."""
    state.must_advance = state.ptr == state.start
    state.start = state.ptr


def _compiled(pattern: str, flags: int) -> Compiled:
    """The code of `pattern`. The traceback of CPython has the frames of `_parser.py` and
    `_compiler.py`, so their error stops the program when nothing catches it."""
    try:
        return compile_code(pattern, flags)
    except PatternError as e:
        e.parsed = True
        raise


# The names of the flags in the `repr` of a pattern, in the order of `pattern_repr` of `sre.c`.
_FLAG_NAMES = [
    ("re.IGNORECASE", SRE_FLAG_IGNORECASE),
    ("re.LOCALE", SRE_FLAG_LOCALE),
    ("re.MULTILINE", SRE_FLAG_MULTILINE),
    ("re.DOTALL", SRE_FLAG_DOTALL),
    ("re.UNICODE", SRE_FLAG_UNICODE),
    ("re.VERBOSE", SRE_FLAG_VERBOSE),
    ("re.DEBUG", SRE_FLAG_DEBUG),
    ("re.ASCII", SRE_FLAG_ASCII),
]


class Pattern[T: str = str]:
    """A compiled regular expression, `PatternObject` of `sre.c`. The default of `endpos` is the
    largest `int` of the prelude, in place of `sys.maxsize`."""

    _pattern: str
    # The low 15 bits of the flags, and the others, which mean nothing and show in the `repr`.
    _flags: int
    _high: int
    _groups: int
    _code: Array[I32]
    _codesize: int
    _groupindex: dict[str, int]
    _indexgroup: list[str | None]
    _templates: dict[str, list[str | int]]

    def __init__(self, pattern: str, flags: Integer) -> None:
        compiled = _compiled(pattern, _low_flags(flags))
        c_int(flags)
        self._pattern = pattern
        self._flags = compiled.flags
        self._high = _high_flags(flags)
        self._groups = compiled.groups
        self._code = compiled.code.words
        self._codesize = len(compiled.code)
        self._groupindex = compiled.groupindex
        self._indexgroup = compiled.indexgroup
        self._templates = {}

    def type_name(self) -> str:
        return "re.Pattern"

    @property
    def pattern(self) -> str:
        """The pattern string from which the RE object was compiled."""
        return self._pattern

    @property
    def flags(self) -> int:
        """The regex matching flags."""
        # The checker of a program takes the type of the property from here, so it is `int`.
        if not -32768 <= self._high <= 32767:
            stop("the flags of a pattern do not fit in 31 bits")
        return self._high * 32768 + self._flags

    @property
    def groups(self) -> int:
        """The number of capturing groups in the pattern."""
        return self._groups

    # The default of `endpos` here and below is the largest `int`, as `sys.maxsize` in CPython. The
    # compiler takes only a literal there.
    def match(
        self, string: str, pos: Integer = 0, endpos: Integer = 1073741823
    ) -> Match[T] | None:
        """Matches zero or more characters at the beginning of the string."""
        state = self._state(string, pos, endpos)
        if not match_state(state):
            return None
        return Match(self, string, state)

    def fullmatch(
        self, string: str, pos: Integer = 0, endpos: Integer = 1073741823
    ) -> Match[T] | None:
        """Matches against all of the string."""
        state = self._state(string, pos, endpos)
        state.match_all = True
        if not match_state(state):
            return None
        return Match(self, string, state)

    def search(
        self, string: str, pos: Integer = 0, endpos: Integer = 1073741823
    ) -> Match[T] | None:
        """Scan through string looking for a match, and return a corresponding match object
        instance. Return None if no position in the string matches."""
        state = self._state(string, pos, endpos)
        if not search_state(state):
            return None
        return Match(self, string, state)

    def findall(
        self, string: str, pos: Integer = 0, endpos: Integer = 1073741823
    ) -> list[str]:
        """Return a list of all non-overlapping matches of pattern in string. A pattern with more
        than one group stops the program, since CPython gives a tuple for each match."""
        groups = self._groups
        if groups > 1:
            stop_unsupported("the findall of a pattern with more than one group")
        state = self._state(string, pos, endpos)
        found: list[str] = []
        while state.start <= state.end:
            if not _search_next(state):
                break
            start, end = span(state, groups)
            # A group without a match gives an empty `str`.
            found.append(string[max(start, 0) : max(end, 0)])
            _advance(state)
        return found

    def finditer(
        self, string: str, pos: Integer = 0, endpos: Integer = 1073741823
    ) -> Iterator[Match[T]]:
        """Return an iterator over all non-overlapping matches for the RE pattern in string. For
        each match, the iterator returns a match object."""
        return _Matches(self, self._state(string, pos, endpos))

    def split(self, string: str, maxsplit: Integer = 0) -> list[str | None]:
        """Split string by the occurrences of pattern."""
        most = size(maxsplit)
        if most < 0:
            return [string]
        groups = self._groups
        state = self._state(string, 0, 1073741823)
        parts: list[str | None] = []
        n = 0
        last = state.start
        while most == 0 or n < most:
            if not _search_next(state):
                break
            parts.append(string[last : state.start])
            for i in range(1, groups + 1):
                start, end = span(state, i)
                parts.append(None if start == -1 else string[start:end])
            n += 1
            last = state.ptr
            _advance(state)
        parts.append(string[last : state.endpos])
        return parts

    def sub(
        self, repl: str | Callable[[Match[str]], str], string: str, count: Integer = 0
    ) -> str:
        """Return the string obtained by replacing the leftmost non-overlapping occurrences of
        pattern in string by the replacement repl."""
        return self._subx(repl, string, count)[0]

    def subn(
        self, repl: str | Callable[[Match[str]], str], string: str, count: Integer = 0
    ) -> tuple[str, int]:
        """Return the tuple (new_string, number_of_subs_made) found by replacing the leftmost
        non-overlapping occurrences of pattern with the replacement repl."""
        return self._subx(repl, string, count)

    def _subx(
        self, repl: str | Callable[[Match[str]], str], string: str, count: Integer
    ) -> tuple[str, int]:
        """`pattern_subx` of `sre.c`. A `str` without a backslash is the replacement as it is,
        and any other `str` is a template, which the search compiles first. A template without
        a group is a literal, which needs no match."""
        most = size(count)
        template: list[str | int] = []
        literal: str | None = None
        if isinstance(repl, str):
            template = [repl] if "\\" not in repl else _compile_template(self, repl)
            first = template[0]
            if len(template) == 1 and isinstance(first, str):
                literal = first
        state = self._state(string, 0, 1073741823)
        parts: list[str] = []
        n = 0
        last = 0
        while most == 0 or n < most:
            if not _search_next(state):
                break
            parts.append(string[last : state.start])
            if literal is not None:
                parts.append(literal)
            elif isinstance(repl, str):
                _expand_into(parts, template, Match(self, string, state))
            else:
                parts.append(repl(Match(self, string, state)))
            last = state.ptr
            n += 1
            _advance(state)
        parts.append(string[last : state.endpos])
        return "".join(parts), n

    def _state(self, string: str, pos: Integer, endpos: Integer) -> State:
        return State(self._code, self._groups + 1, string, size(pos), size(endpos))

    def __copy__(self) -> Pattern[T]:
        return self

    def __deepcopy__(self, memo: object, /) -> Pattern[T]:
        return self

    def __eq__(self, other: object) -> bool:
        """`pattern_richcompare`: Returns `True` if `other` is a pattern with the flags, the code
        and the text of this one, `False` otherwise."""
        o = exact(self, other)
        if o is None:
            return False
        if self is o:
            return True
        if (
            self._flags != o._flags
            or self._high != o._high
            or self._codesize != o._codesize
        ):
            return False
        for i in range(self._codesize):
            if i32_int(array_get(self._code, i)) != i32_int(array_get(o._code, i)):
                return False
        return self._pattern == o._pattern

    def __hash__(self) -> int:  # noqa: PLE0309 -- `stop` never returns
        stop_unsupported("the hash of a re.Pattern")

    def __repr__(self) -> str:
        """`pattern_repr`, which leaves out `re.UNICODE` when it is the only flag of the locale,
        as it is for every pattern of `str` without `re.ASCII`."""
        flags = self._flags
        locale = SRE_FLAG_LOCALE | SRE_FLAG_UNICODE | SRE_FLAG_ASCII
        if flags & locale == SRE_FLAG_UNICODE:
            flags &= ~SRE_FLAG_UNICODE
        names: list[str] = []
        for name, value in _FLAG_NAMES:
            if flags & value:
                names.append(name)
                flags &= ~value
        # C prints 32 bits without a sign.
        unknown = plus(times(self._high & 131071, 32768), flags)
        if not same_int(unknown, 0):
            names.append(hex(unknown))
        text = repr(self._pattern)[:200]
        if names:
            return "re.compile(" + text + ", " + "|".join(names) + ")"
        return "re.compile(" + text + ")"


class Match[T: str = str]:
    """The result of a match, `MatchObject` of `sre.c`. `marks` has the start and the end of the
    match and of each group, -1 for a group without a match."""

    _string: str
    _re: Pattern[T]
    _pos: int
    _endpos: int
    _lastindex: int
    _marks: list[int]

    def __init__(self, pattern: Pattern[T], string: str, state: State) -> None:
        self._string = string
        self._re = pattern
        self._pos = state.pos
        self._endpos = state.endpos
        self._lastindex = state.lastindex
        self._marks = spans(state, pattern._groups)

    def type_name(self) -> str:
        return "re.Match"

    @property
    def pos(self) -> int:
        """The index into the string at which the RE engine started looking for a match."""
        return self._pos

    @property
    def endpos(self) -> int:
        """The index into the string beyond which the RE engine will not go."""
        return self._endpos

    @property
    def lastindex(self) -> int | None:
        """The integer index of the last matched capturing group."""
        if self._lastindex >= 0:
            return self._lastindex
        return None

    @property
    def lastgroup(self) -> str | None:
        """The name of the last matched capturing group."""
        if self._lastindex >= 0:
            return self._re._indexgroup[self._lastindex]
        return None

    @property
    def string(self) -> str:
        """The string passed to match() or search()."""
        return self._string

    @property
    def re(self) -> Pattern[T]:
        """The regular expression object."""
        return self._re

    @property
    def regs(self) -> tuple[tuple[int, int], ...]:
        regs: list[tuple[int, int]] = []
        for i in range(self._re._groups + 1):
            regs.append((self._marks[2 * i], self._marks[2 * i + 1]))
        return tuple(regs)

    def _index(self, group: Integer | str) -> int:
        """`match_getindex`: The number of `group`, which raises `IndexError` for a group that
        the pattern does not have."""
        i = -1
        if not isinstance(group, str):
            i = bound(group)
        else:
            found = self._re._groupindex.get(group)
            if found is not None:
                i = found
        if i < 0 or i > self._re._groups:
            raise IndexError("no such group")
        return i

    def _slice(self, i: int) -> str | None:
        """`match_getslice_by_index` with the default `None`."""
        start = self._marks[2 * i]
        if start < 0:
            return None
        return self._string[start : self._marks[2 * i + 1]]

    @overload
    def group(self, group: Literal[0] = 0, /) -> str: ...
    @overload
    def group(self, group: str | Integer, /) -> str | None: ...
    def group(self, group: str | Integer = 0, /) -> str | None:
        """Return subgroup(s) of the match by indices or names. For 0 returns the entire
        match."""
        return self._slice(self._index(group))

    @overload
    def __getitem__(self, key: Literal[0], /) -> str: ...
    @overload
    def __getitem__(self, key: Integer | str, /) -> str | None: ...
    def __getitem__(self, key: Integer | str, /) -> str | None:
        """Return self[key]."""
        return self._slice(self._index(key))

    @overload
    def groups(self) -> tuple[str | None, ...]: ...
    @overload
    def groups[D](self, default: D) -> tuple[str | D, ...]: ...
    def groups(self, default: object = None) -> tuple[object, ...]:
        """Return a tuple containing all the subgroups of the match, from 1. The default argument
        is used for groups that did not participate in the match."""
        items: list[object] = []
        for i in range(1, self._re._groups + 1):
            text = self._slice(i)
            items.append(default if text is None else text)
        return tuple(items)

    @overload
    def groupdict(self) -> dict[str, str | None]: ...
    @overload
    def groupdict[D](self, default: D) -> dict[str, str | D]: ...
    def groupdict(self, default: object = None) -> dict[str, object]:
        """Return a dictionary containing all the named subgroups of the match, keyed by the
        subgroup name. The default argument is used for groups that did not participate in the
        match."""
        result: dict[str, object] = {}
        for name, i in self._re._groupindex.items():
            text = self._slice(i)
            result[name] = default if text is None else text
        return result

    def start(self, group: Integer | str = 0, /) -> int:
        """Return index of the start of the substring matched by group."""
        return self._marks[2 * self._index(group)]

    def end(self, group: Integer | str = 0, /) -> int:
        """Return index of the end of the substring matched by group."""
        return self._marks[2 * self._index(group) + 1]

    def span(self, group: Integer | str = 0, /) -> tuple[int, int]:
        """For match object m, return the 2-tuple (m.start(group), m.end(group))."""
        i = self._index(group)
        return (self._marks[2 * i], self._marks[2 * i + 1])

    def expand(self, template: str) -> str:
        """Return the string obtained by doing backslash substitution on the string template, as
        done by the sub() method."""
        return _expand(_compile_template(self._re, template), self)

    def __copy__(self) -> Match[T]:
        return self

    def __deepcopy__(self, memo: object, /) -> Match[T]:
        return self

    def __repr__(self) -> str:
        """`match_repr`, which cuts the `repr` of the match at 50 characters."""
        whole = self._string[self._marks[0] : self._marks[1]]
        return (
            "<re.Match object; span=("
            + str(self._marks[0])
            + ", "
            + str(self._marks[1])
            + "), match="
            + repr(whole)[:50]
            + ">"
        )


class _Matches[T: str = str](Iter[Match[T]]):
    """The iterator of `finditer`, `ScannerObject` of `sre.c` with the `search` of its `next`.
    CPython writes it as a `callable_iterator`."""

    _pattern: Pattern[T]
    _state: State
    _done: bool

    def __init__(self, pattern: Pattern[T], state: State) -> None:
        self._pattern = pattern
        self._state = state
        self._done = False

    def type_name(self) -> str:
        return "callable_iterator"

    def __iter__(self) -> _Matches[T]:
        return self

    def next(self) -> tuple[bool, Match[T]]:
        """`_sre_SRE_Scanner_search_impl`: the next match, and `False` once a search failed."""
        state = self._state
        if self._done:
            return False, unset()
        if not _search_next(state):
            self._done = True
            return False, unset()
        found = Match(self._pattern, state.string, state)
        _advance(state)
        return True, found
