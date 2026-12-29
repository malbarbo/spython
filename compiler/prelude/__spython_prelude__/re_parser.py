"""The parser of the regular expressions, `re/_parser.py` of CPython 3.13.5 with types, in the
same order.

A pair `(op, av)` of CPython is an `Item`. The tokenizer gives `""` at the end of the pattern,
where CPython gives `None`. A pattern is always a `str`, and the dump of `re.DEBUG` stops the
program. A number of the pattern goes through `_at_least` before `int`, because CPython takes
numbers that the `int` of spython does not hold."""

from __spython_prelude__.intrinsics import exact, same, stop, stop_unsupported
from __spython_prelude__.re_constants import (
    ANY,
    ASSERT,
    ASSERT_NOT,
    AT,
    AT_BEGINNING,
    AT_BEGINNING_STRING,
    AT_BOUNDARY,
    AT_END,
    AT_END_STRING,
    AT_NON_BOUNDARY,
    ATOMIC_GROUP,
    BRANCH,
    CATEGORY,
    CATEGORY_DIGIT,
    CATEGORY_NOT_DIGIT,
    CATEGORY_NOT_SPACE,
    CATEGORY_NOT_WORD,
    CATEGORY_SPACE,
    CATEGORY_WORD,
    FAILURE,
    GROUPREF,
    GROUPREF_EXISTS,
    IN,
    LITERAL,
    MAX_REPEAT,
    MAXGROUPS,
    MAXREPEAT,
    MIN_REPEAT,
    NEGATE,
    NOT_LITERAL,
    POSSESSIVE_REPEAT,
    RANGE,
    SRE_FLAG_ASCII,
    SRE_FLAG_DEBUG,
    SRE_FLAG_DOTALL,
    SRE_FLAG_IGNORECASE,
    SRE_FLAG_LOCALE,
    SRE_FLAG_MULTILINE,
    SRE_FLAG_UNICODE,
    SRE_FLAG_VERBOSE,
    SUBPATTERN,
    SUCCESS,
    PatternError,
)

SPECIAL_CHARS = ".\\[{()*+?^$|"
REPEAT_CHARS = "*+?{"

DIGITS = frozenset("0123456789")

OCTDIGITS = frozenset("01234567")
HEXDIGITS = frozenset("0123456789abcdefABCDEF")
ASCIILETTERS = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")

WHITESPACE = frozenset(" \t\n\r\v\f")

_REPEATCODES = frozenset({MIN_REPEAT, MAX_REPEAT, POSSESSIVE_REPEAT})
_UNITCODES = frozenset({ANY, RANGE, IN, LITERAL, NOT_LITERAL, CATEGORY})

# The text of MAXREPEAT and of MAXGROUPS, and of the MAXREPEAT of CPython, for `_at_least`.
_MAXREPEAT_DIGITS = str(MAXREPEAT)
_MAXGROUPS_DIGITS = str(MAXGROUPS)
_CPYTHON_MAXREPEAT_DIGITS = "4294967295"


class Item:
    """An item of a pattern. `a` is the literal, the position of `AT`, the category, the group, the
    direction of an assertion or the minimum of a repeat, with -1 for the group of a `SUBPATTERN`
    that captures nothing. `b` is the end of a `RANGE`, the maximum of a repeat or the flags that
    a group adds, and `c` the flags that a group removes. `sub` is the pattern of a repeat, of a
    group, of an assertion and of an atomic group, `subs` holds the branches of `BRANCH` and of
    `GROUPREF_EXISTS`, and `items` the items of `IN`. A `CHARSET` holds its 256 bits in `bits`,
    and a `BIGCHARSET` holds there its blocks of 256 bits, with the block of each 256 code points
    in `blocks`."""

    op: int
    a: int
    b: int
    c: int
    sub: SubPattern
    subs: list[SubPattern]
    items: list[Item]
    bits: list[bool]
    blocks: list[int]

    def __init__(self, op: int, a: int = 0, b: int = 0) -> None:
        self.op = op
        self.a = a
        self.b = b
        self.c = 0
        self.sub = NO_PATTERN
        self.subs = []
        self.items = []
        self.bits = []
        self.blocks = []

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is an item that the tuple of CPython finds equal, `False`
        otherwise. The tuple compares the patterns by identity and the rest by value."""
        o = exact(self, other)
        if o is None:
            return False
        if self.op != o.op or self.a != o.a or self.b != o.b or self.c != o.c:
            return False
        if not same(self.sub, o.sub) or len(self.subs) != len(o.subs):
            return False
        for i in range(len(self.subs)):
            if not same(self.subs[i], o.subs[i]):
                return False
        return self.items == o.items and self.bits == o.bits and self.blocks == o.blocks

    def __hash__(self) -> int:
        """A hash that agrees with `__eq__`. The `hash` of a tuple does not fit in an `int` of the
        prelude, and `_uniq` keeps the order of the items whatever their hash."""
        return self.op ^ self.a ^ self.b ^ self.c


def _repeat(op: int, min: int, max: int, item: SubPattern) -> Item:
    repeat = Item(op, min, max)
    repeat.sub = item
    return repeat


def _subpattern(group: int, add_flags: int, del_flags: int, p: SubPattern) -> Item:
    item = Item(SUBPATTERN, group, add_flags)
    item.c = del_flags
    item.sub = p
    return item


def _with_sub(op: int, a: int, p: SubPattern) -> Item:
    item = Item(op, a)
    item.sub = p
    return item


def _with_subs(op: int, a: int, subs: list[SubPattern]) -> Item:
    item = Item(op, a)
    item.subs = subs
    return item


def _in(items: list[Item]) -> Item:
    item = Item(IN)
    item.items = items
    return item


FLAGS = {
    # standard flags
    "i": SRE_FLAG_IGNORECASE,
    "L": SRE_FLAG_LOCALE,
    "m": SRE_FLAG_MULTILINE,
    "s": SRE_FLAG_DOTALL,
    "x": SRE_FLAG_VERBOSE,
    # extensions
    "a": SRE_FLAG_ASCII,
    "u": SRE_FLAG_UNICODE,
}

TYPE_FLAGS = SRE_FLAG_ASCII | SRE_FLAG_LOCALE | SRE_FLAG_UNICODE
GLOBAL_FLAGS = SRE_FLAG_DEBUG

# Maximal value returned by SubPattern.getwidth().
# Must be larger than MAXREPEAT, MAXCODE and sys.maxsize.
MAXWIDTH = 18446744073709551616.0


class State:
    # keeps track of state for parsing
    flags: int
    groupdict: dict[str, int]
    groupwidths: list[tuple[float, float] | None]
    lookbehindgroups: int | None
    grouprefpos: dict[int, int]
    # A repeat count that the `int` of spython does not hold, which stops the program after
    # the parse, so that a later error of the parse still raises.
    too_large: bool

    def __init__(self) -> None:
        self.flags = 0
        self.groupdict = {}
        self.groupwidths = [None]  # group 0
        self.lookbehindgroups = None
        self.grouprefpos = {}
        self.too_large = False

    @property
    def groups(self) -> int:
        return len(self.groupwidths)

    def opengroup(self, name: str | None = None) -> int:
        gid = self.groups
        self.groupwidths.append(None)
        if self.groups > MAXGROUPS:
            raise PatternError("too many groups")
        if name is not None:
            ogid = self.groupdict.get(name, None)
            if ogid is not None:
                raise PatternError(
                    "redefinition of group name %r as group %d; was group %d"
                    % (name, gid, ogid)
                )
            self.groupdict[name] = gid
        return gid

    def closegroup(self, gid: int, p: SubPattern) -> None:
        self.groupwidths[gid] = p.getwidth()

    def checkgroup(self, gid: int) -> bool:
        return gid < self.groups and self.groupwidths[gid] is not None

    def checklookbehindgroup(self, gid: int, source: Tokenizer) -> None:
        if self.lookbehindgroups is not None:
            if not self.checkgroup(gid):
                raise source.error("cannot refer to an open group")
            if gid >= self.lookbehindgroups:
                raise source.error(
                    "cannot refer to group defined in the same lookbehind subpattern"
                )


class SubPattern:
    # a subpattern, in intermediate form
    state: State
    data: list[Item]
    width: tuple[float, float] | None

    def __init__(self, state: State, data: list[Item] | None = None) -> None:
        self.state = state
        if data is None:
            data = []
        self.data = data
        self.width = None

    def __len__(self) -> int:
        return len(self.data)

    def __getitem__(self, index: int) -> Item:
        return self.data[index]

    def append(self, code: Item) -> None:
        self.data.append(code)

    def getwidth(self) -> tuple[float, float]:
        # determine the width (min, max) for this subpattern
        if self.width is not None:
            return self.width
        lo = hi = 0.0
        for item in self.data:
            op = item.op
            if op == BRANCH:
                i = MAXWIDTH
                j = 0.0
                for av in item.subs:
                    l, h = av.getwidth()
                    i = min(i, l)
                    j = max(j, h)
                lo = lo + i
                hi = hi + j
            elif op == ATOMIC_GROUP or op == SUBPATTERN:
                i, j = item.sub.getwidth()
                lo = lo + i
                hi = hi + j
            elif op in _REPEATCODES:
                i, j = item.sub.getwidth()
                lo = lo + i * item.a
                if item.b == MAXREPEAT and j:
                    hi = MAXWIDTH
                else:
                    hi = hi + j * item.b
            elif op in _UNITCODES:
                lo = lo + 1
                hi = hi + 1
            elif op == GROUPREF:
                width = self.state.groupwidths[item.a]
                if width is None:
                    stop_unsupported("a reference to an open group in a pattern")
                i, j = width
                lo = lo + i
                hi = hi + j
            elif op == GROUPREF_EXISTS:
                i, j = item.subs[0].getwidth()
                if len(item.subs) == 2:
                    l, h = item.subs[1].getwidth()
                    i = min(i, l)
                    j = max(j, h)
                else:
                    i = 0.0
                lo = lo + i
                hi = hi + j
            elif op == SUCCESS:
                break
        self.width = min(lo, MAXWIDTH), min(hi, MAXWIDTH)
        return self.width


# The pattern of an item that has none.
NO_PATTERN = SubPattern(State())


ESCAPES = {
    r"\a": Item(LITERAL, ord("\a")),
    r"\b": Item(LITERAL, ord("\b")),
    r"\f": Item(LITERAL, ord("\f")),
    r"\n": Item(LITERAL, ord("\n")),
    r"\r": Item(LITERAL, ord("\r")),
    r"\t": Item(LITERAL, ord("\t")),
    r"\v": Item(LITERAL, ord("\v")),
    r"\\": Item(LITERAL, ord("\\")),
}

CATEGORIES = {
    r"\A": Item(AT, AT_BEGINNING_STRING),  # start of string
    r"\b": Item(AT, AT_BOUNDARY),
    r"\B": Item(AT, AT_NON_BOUNDARY),
    r"\d": _in([Item(CATEGORY, CATEGORY_DIGIT)]),
    r"\D": _in([Item(CATEGORY, CATEGORY_NOT_DIGIT)]),
    r"\s": _in([Item(CATEGORY, CATEGORY_SPACE)]),
    r"\S": _in([Item(CATEGORY, CATEGORY_NOT_SPACE)]),
    r"\w": _in([Item(CATEGORY, CATEGORY_WORD)]),
    r"\W": _in([Item(CATEGORY, CATEGORY_NOT_WORD)]),
    r"\Z": Item(AT, AT_END_STRING),  # end of string
}


class Tokenizer:
    string: str
    index: int
    next: str

    def __init__(self, string: str) -> None:
        self.string = string
        self.index = 0
        self.next = ""
        self._next()

    def _next(self) -> None:
        index = self.index
        if index >= len(self.string):
            self.next = ""
            return
        char = self.string[index]
        if char == "\\":
            index += 1
            if index >= len(self.string):
                raise PatternError(
                    "bad escape (end of pattern)", self.string, len(self.string) - 1
                )
            char += self.string[index]
        self.index = index + 1
        self.next = char

    def match(self, char: str) -> bool:
        if char == self.next:
            self._next()
            return True
        return False

    def get(self) -> str:
        this = self.next
        self._next()
        return this

    def getwhile(self, n: int, charset: frozenset[str]) -> str:
        result = ""
        for _ in range(n):
            c = self.next
            if c not in charset:
                break
            result += c
            self._next()
        return result

    def getuntil(self, terminator: str, name: str) -> str:
        result = ""
        while True:
            c = self.next
            self._next()
            if not c:
                if not result:
                    raise self.error("missing " + name)
                raise self.error(
                    "missing %s, unterminated name" % terminator, len(result)
                )
            if c == terminator:
                if not result:
                    raise self.error("missing " + name, 1)
                break
            result += c
        return result

    def tell(self) -> int:
        return self.index - len(self.next)

    def seek(self, index: int) -> None:
        self.index = index
        self._next()

    def error(self, msg: str, offset: int = 0) -> PatternError:
        return PatternError(msg, self.string, self.tell() - offset)

    def checkgroupname(self, name: str, offset: int) -> None:
        if not name.isidentifier():
            msg = "bad character in group name %r" % name
            raise self.error(msg, len(name) + offset)


def _at_least(digits: str, bound: str) -> bool:
    """Returns `True` if `digits`, decimal digits in ASCII, give a number that is not below
    `bound`, the digits of a number without zeros at the left, `False` otherwise."""
    d = digits.lstrip("0")
    return len(d) > len(bound) or len(d) == len(bound) and d >= bound


def _count(digits: str) -> int:
    """The number of a repeat, from `digits` in ASCII, and `MAXREPEAT` from there on. CPython
    raises `OverflowError` from its own `MAXREPEAT`."""
    if _at_least(digits, _CPYTHON_MAXREPEAT_DIGITS):
        raise OverflowError("the repetition number is too large")
    if _at_least(digits, _MAXREPEAT_DIGITS):
        return MAXREPEAT
    return int(digits)


def _code_point(digits: str) -> int:
    """The code point of `digits`, hexadecimal digits in ASCII, or -1 above 0x10FFFF, where `chr`
    raises `ValueError`."""
    value = 0
    for d in digits:
        value = value * 16 + int(d, 16)
        if value > 0x10FFFF:
            return -1
    return value


def _class_escape(source: Tokenizer, escape: str) -> Item:
    # handle escape code inside character class
    code = ESCAPES.get(escape)
    if code is not None:
        return code
    code = CATEGORIES.get(escape)
    if code is not None and code.op == IN:
        return code
    c = escape[1:2]
    if c == "x":
        # hexadecimal escape (exactly two digits)
        escape += source.getwhile(2, HEXDIGITS)
        if len(escape) != 4:
            raise source.error("incomplete escape %s" % escape, len(escape))
        digits = escape[2:]
        return Item(LITERAL, int(digits, 16))
    elif c == "u":
        # unicode escape (exactly four digits)
        escape += source.getwhile(4, HEXDIGITS)
        if len(escape) != 6:
            raise source.error("incomplete escape %s" % escape, len(escape))
        digits = escape[2:]
        return Item(LITERAL, int(digits, 16))
    elif c == "U":
        # unicode escape (exactly eight digits)
        escape += source.getwhile(8, HEXDIGITS)
        if len(escape) != 10:
            raise source.error("incomplete escape %s" % escape, len(escape))
        code_point = _code_point(escape[2:])
        if code_point >= 0:
            return Item(LITERAL, code_point)
    elif c == "N":
        # named unicode escape e.g. \N{EM DASH}
        if not source.match("{"):
            raise source.error("missing {")
        source.getuntil("}", "character name")
        stop_unsupported("a name of a character in a pattern, which needs unicodedata")
    elif c in OCTDIGITS:
        # octal escape (up to three digits)
        escape += source.getwhile(2, OCTDIGITS)
        value = int(escape[1:], 8)
        if value > 0o377:
            raise source.error(
                "octal escape value %s outside of range 0-0o377" % escape, len(escape)
            )
        return Item(LITERAL, value)
    elif c not in DIGITS and len(escape) == 2:
        if c in ASCIILETTERS:
            raise source.error("bad escape %s" % escape, len(escape))
        return Item(LITERAL, ord(escape[1]))
    raise source.error("bad escape %s" % escape, len(escape))


def _escape(source: Tokenizer, escape: str, state: State) -> Item:
    # handle escape code in expression
    code = CATEGORIES.get(escape)
    if code is not None:
        return code
    code = ESCAPES.get(escape)
    if code is not None:
        return code
    c = escape[1:2]
    if c == "x":
        # hexadecimal escape
        escape += source.getwhile(2, HEXDIGITS)
        if len(escape) != 4:
            raise source.error("incomplete escape %s" % escape, len(escape))
        digits = escape[2:]
        return Item(LITERAL, int(digits, 16))
    elif c == "u":
        # unicode escape (exactly four digits)
        escape += source.getwhile(4, HEXDIGITS)
        if len(escape) != 6:
            raise source.error("incomplete escape %s" % escape, len(escape))
        digits = escape[2:]
        return Item(LITERAL, int(digits, 16))
    elif c == "U":
        # unicode escape (exactly eight digits)
        escape += source.getwhile(8, HEXDIGITS)
        if len(escape) != 10:
            raise source.error("incomplete escape %s" % escape, len(escape))
        code_point = _code_point(escape[2:])
        if code_point >= 0:
            return Item(LITERAL, code_point)
    elif c == "N":
        # named unicode escape e.g. \N{EM DASH}
        if not source.match("{"):
            raise source.error("missing {")
        source.getuntil("}", "character name")
        stop_unsupported("a name of a character in a pattern, which needs unicodedata")
    elif c == "0":
        # octal escape
        escape += source.getwhile(2, OCTDIGITS)
        return Item(LITERAL, int(escape[1:], 8))
    elif c in DIGITS:
        # octal escape *or* decimal group reference (sigh)
        if source.next in DIGITS:
            escape += source.get()
            if (
                escape[1] in OCTDIGITS
                and escape[2] in OCTDIGITS
                and source.next in OCTDIGITS
            ):
                # got three octal digits; this is an octal escape
                escape += source.get()
                value = int(escape[1:], 8)
                if value > 0o377:
                    raise source.error(
                        "octal escape value %s outside of range 0-0o377" % escape,
                        len(escape),
                    )
                return Item(LITERAL, value)
        # not an octal escape, so this is a group reference
        group = int(escape[1:])
        if group < state.groups:
            if not state.checkgroup(group):
                raise source.error("cannot refer to an open group", len(escape))
            state.checklookbehindgroup(group, source)
            return Item(GROUPREF, group)
        raise source.error("invalid group reference %d" % group, len(escape) - 1)
    elif len(escape) == 2:
        if c in ASCIILETTERS:
            raise source.error("bad escape %s" % escape, len(escape))
        return Item(LITERAL, ord(escape[1]))
    raise source.error("bad escape %s" % escape, len(escape))


def _uniq(items: list[Item]) -> list[Item]:
    return list(dict.fromkeys(items))


def _parse_sub(
    source: Tokenizer, state: State, verbose: bool, nested: int
) -> SubPattern:
    # parse an alternation: a|b|c

    # CPython raises RecursionError near 490 nested groups, and each group is two levels.
    if nested >= 200:
        stop_unsupported("a pattern with 100 or more nested groups")
    items: list[SubPattern] = []
    while True:
        items.append(
            _parse(source, state, verbose, nested + 1, nested == 0 and not items)
        )
        if not source.match("|"):
            break
        if not nested:
            verbose = state.flags & SRE_FLAG_VERBOSE != 0

    if len(items) == 1:
        return items[0]

    subpattern = SubPattern(state)

    # check if all items share a common prefix
    while True:
        prefix: Item | None = None
        for item in items:
            if not item:
                break
            if prefix is None:
                prefix = item[0]
            elif item[0] != prefix:
                break
        else:
            # all subitems start with a common "prefix".
            # move it out of the branch
            for item in items:
                del item.data[0]
            if prefix is not None:
                subpattern.append(prefix)
            continue  # check next one
        break

    # check if the branch can be replaced by a character set
    set: list[Item] = []
    for item in items:
        if len(item) != 1:
            break
        code = item[0]
        if code.op == LITERAL:
            set.append(code)
        elif code.op == IN and code.items[0].op != NEGATE:
            set.extend(code.items)
        else:
            break
    else:
        # we can store this as a character set instead of a
        # branch (the compiler may optimize this even more)
        subpattern.append(_in(_uniq(set)))
        return subpattern

    subpattern.append(_with_subs(BRANCH, 0, items))
    return subpattern


def _parse(
    source: Tokenizer, state: State, verbose: bool, nested: int, first: bool = False
) -> SubPattern:
    # parse a simple pattern
    subpattern = SubPattern(state)

    while True:
        this = source.next
        if not this:
            break  # end of pattern
        if this in "|)":
            break  # end of subpattern
        source.get()

        if verbose:
            # skip whitespace and comments
            if this in WHITESPACE:
                continue
            if this == "#":
                while True:
                    this = source.get()
                    if not this or this == "\n":
                        break
                continue

        if this[0] == "\\":
            code = _escape(source, this, state)
            subpattern.append(code)

        elif this not in SPECIAL_CHARS:
            subpattern.append(Item(LITERAL, ord(this)))

        elif this == "[":
            here = source.tell() - 1
            # character set
            set: list[Item] = []
            if source.next == "[":
                stop_unsupported(
                    "a pattern with a possible nested set, which gives FutureWarning"
                )
            negate = source.match("^")
            # check remaining characters
            while True:
                this = source.get()
                if not this:
                    raise source.error(
                        "unterminated character set", source.tell() - here
                    )
                if this == "]" and set:
                    break
                elif this[0] == "\\":
                    code1 = _class_escape(source, this)
                else:
                    if set and this in "-&~|" and source.next == this:
                        stop_unsupported(
                            "a pattern with a possible set operation, which gives FutureWarning"
                        )
                    code1 = Item(LITERAL, ord(this))
                if source.match("-"):
                    # potential range
                    that = source.get()
                    if not that:
                        raise source.error(
                            "unterminated character set", source.tell() - here
                        )
                    if that == "]":
                        if code1.op == IN:
                            code1 = code1.items[0]
                        set.append(code1)
                        set.append(Item(LITERAL, ord("-")))
                        break
                    if that[0] == "\\":
                        code2 = _class_escape(source, that)
                    else:
                        if that == "-":
                            stop_unsupported(
                                "a pattern with a possible set difference, which gives FutureWarning"
                            )
                        code2 = Item(LITERAL, ord(that))
                    if code1.op != LITERAL or code2.op != LITERAL:
                        msg = "bad character range %s-%s" % (this, that)
                        raise source.error(msg, len(this) + 1 + len(that))
                    lo = code1.a
                    hi = code2.a
                    if hi < lo:
                        msg = "bad character range %s-%s" % (this, that)
                        raise source.error(msg, len(this) + 1 + len(that))
                    set.append(Item(RANGE, lo, hi))
                else:
                    if code1.op == IN:
                        code1 = code1.items[0]
                    set.append(code1)

            set = _uniq(set)
            # XXX: <fl> should move set optimization to compiler!
            if len(set) == 1 and set[0].op == LITERAL:
                # optimization
                if negate:
                    subpattern.append(Item(NOT_LITERAL, set[0].a))
                else:
                    subpattern.append(set[0])
            else:
                if negate:
                    set.insert(0, Item(NEGATE))
                # charmap optimization can't be added here because
                # global flags still are not known
                subpattern.append(_in(set))

        elif this in REPEAT_CHARS:
            # repeat previous item
            here = source.tell()
            if this == "?":
                min, max = 0, 1
            elif this == "*":
                min, max = 0, MAXREPEAT

            elif this == "+":
                min, max = 1, MAXREPEAT
            elif this == "{":
                if source.next == "}":
                    subpattern.append(Item(LITERAL, ord(this)))
                    continue

                min, max = 0, MAXREPEAT
                lo = _digits(source)
                hi = _digits(source) if source.match(",") else lo
                if not source.match("}"):
                    subpattern.append(Item(LITERAL, ord(this)))
                    source.seek(here)
                    continue

                if lo:
                    min = _count(lo)
                if hi:
                    max = _count(hi)
                if hi and not _at_least(hi, lo.lstrip("0")):
                    raise source.error(
                        "min repeat greater than max repeat", source.tell() - here
                    )
                if min == MAXREPEAT or hi and max == MAXREPEAT:
                    state.too_large = True
            else:
                stop("an unsupported quantifier")
            # figure out which item to repeat
            if not subpattern or subpattern[-1].op == AT:
                raise source.error(
                    "nothing to repeat", source.tell() - here + len(this)
                )
            item = SubPattern(state, subpattern.data[-1:])
            if item[0].op in _REPEATCODES:
                raise source.error("multiple repeat", source.tell() - here + len(this))
            if item[0].op == SUBPATTERN:
                group = item[0]
                if group.a == -1 and not group.b and not group.c:
                    item = group.sub
            if source.match("?"):
                # Non-Greedy Match
                subpattern.data[-1] = _repeat(MIN_REPEAT, min, max, item)
            elif source.match("+"):
                # Possessive Match (Always Greedy)
                subpattern.data[-1] = _repeat(POSSESSIVE_REPEAT, min, max, item)
            else:
                # Greedy Match
                subpattern.data[-1] = _repeat(MAX_REPEAT, min, max, item)

        elif this == ".":
            subpattern.append(Item(ANY))

        elif this == "(":
            start = source.tell() - 1
            capture = True
            atomic = False
            name: str | None = None
            add_flags = 0
            del_flags = 0
            if source.match("?"):
                # options
                char = source.get()
                if not char:
                    raise source.error("unexpected end of pattern")
                if char == "P":
                    # python extensions
                    if source.match("<"):
                        # named group: skip forward to end of name
                        name = source.getuntil(">", "group name")
                        source.checkgroupname(name, 1)
                    elif source.match("="):
                        # named backreference
                        name = source.getuntil(")", "group name")
                        source.checkgroupname(name, 1)
                        gid = state.groupdict.get(name)
                        if gid is None:
                            msg = "unknown group name %r" % name
                            raise source.error(msg, len(name) + 1)
                        if not state.checkgroup(gid):
                            raise source.error(
                                "cannot refer to an open group", len(name) + 1
                            )
                        state.checklookbehindgroup(gid, source)
                        subpattern.append(Item(GROUPREF, gid))
                        continue

                    else:
                        char = source.get()
                        if not char:
                            raise source.error("unexpected end of pattern")
                        raise source.error("unknown extension ?P" + char, len(char) + 2)
                elif char == ":":
                    # non-capturing group
                    capture = False
                elif char == "#":
                    # comment
                    while True:
                        if not source.next:
                            raise source.error(
                                "missing ), unterminated comment", source.tell() - start
                            )
                        if source.get() == ")":
                            break
                    continue

                elif char in "=!<":
                    # lookahead assertions
                    dir = 1
                    lookbehindgroups: int | None = None
                    if char == "<":
                        char = source.get()
                        if not char:
                            raise source.error("unexpected end of pattern")
                        if char not in "=!":
                            raise source.error(
                                "unknown extension ?<" + char, len(char) + 2
                            )
                        dir = -1  # lookbehind
                        lookbehindgroups = _lookbehindgroups(state)
                        if lookbehindgroups is None:
                            state.lookbehindgroups = state.groups
                    p = _parse_sub(source, state, verbose, nested + 1)
                    if dir < 0 and lookbehindgroups is None:
                        state.lookbehindgroups = None
                    if not source.match(")"):
                        raise source.error(
                            "missing ), unterminated subpattern", source.tell() - start
                        )
                    if char == "=":
                        subpattern.append(_with_sub(ASSERT, dir, p))
                    elif p:
                        subpattern.append(_with_sub(ASSERT_NOT, dir, p))
                    else:
                        subpattern.append(Item(FAILURE))
                    continue

                elif char == "(":
                    # conditional backreference group
                    condname = source.getuntil(")", "group name")
                    if not (condname.isdecimal() and condname.isascii()):
                        source.checkgroupname(condname, 1)
                        found = state.groupdict.get(condname)
                        if found is None:
                            msg = "unknown group name %r" % condname
                            raise source.error(msg, len(condname) + 1)
                        condgroup = found
                    else:
                        if not condname.lstrip("0"):
                            raise source.error("bad group number", len(condname) + 1)
                        if _at_least(condname, _MAXGROUPS_DIGITS):
                            msg = "invalid group reference %s" % condname.lstrip("0")
                            raise source.error(msg, len(condname) + 1)
                        condgroup = int(condname)
                        if condgroup not in state.grouprefpos:
                            state.grouprefpos[condgroup] = (
                                source.tell() - len(condname) - 1
                            )
                    state.checklookbehindgroup(condgroup, source)
                    item_yes = _parse(source, state, verbose, nested + 1)
                    if source.match("|"):
                        item_no = _parse(source, state, verbose, nested + 1)
                        if source.next == "|":
                            raise source.error(
                                "conditional backref with more than two branches"
                            )
                        branches = [item_yes, item_no]
                    else:
                        branches = [item_yes]
                    if not source.match(")"):
                        raise source.error(
                            "missing ), unterminated subpattern", source.tell() - start
                        )
                    subpattern.append(_with_subs(GROUPREF_EXISTS, condgroup, branches))
                    continue

                elif char == ">":
                    # non-capturing, atomic group
                    capture = False
                    atomic = True
                elif char in FLAGS or char == "-":
                    # flags
                    flags = _parse_flags(source, state, char)
                    if flags is None:  # global flags
                        if not first or subpattern:
                            raise source.error(
                                "global flags not at the start of the expression",
                                source.tell() - start,
                            )
                        verbose = state.flags & SRE_FLAG_VERBOSE != 0
                        continue

                    add_flags, del_flags = flags
                    capture = False
                else:
                    raise source.error("unknown extension ?" + char, len(char) + 1)

            # parse group contents
            if capture:
                try:
                    group = state.opengroup(name)
                except PatternError as err:
                    raise source.error(err.msg, len(name or "") + 1) from None
            else:
                group = -1
            sub_verbose: bool = (verbose or add_flags & SRE_FLAG_VERBOSE != 0) and not (
                del_flags & SRE_FLAG_VERBOSE
            )
            p = _parse_sub(source, state, sub_verbose, nested + 1)
            if not source.match(")"):
                raise source.error(
                    "missing ), unterminated subpattern", source.tell() - start
                )
            if group != -1:
                state.closegroup(group, p)
            if atomic:
                subpattern.append(_with_sub(ATOMIC_GROUP, 0, p))
            else:
                subpattern.append(_subpattern(group, add_flags, del_flags, p))

        elif this == "^":
            subpattern.append(Item(AT, AT_BEGINNING))

        elif this == "$":
            subpattern.append(Item(AT, AT_END))

        else:
            stop("an unsupported special character")

    # unpack non-capturing groups
    for i in range(len(subpattern) - 1, -1, -1):
        item = subpattern[i]
        if item.op == SUBPATTERN and item.a == -1 and not item.b and not item.c:
            subpattern.data[i : i + 1] = item.sub.data

    return subpattern


def _lookbehindgroups(state: State) -> int | None:
    """The `lookbehindgroups` of `state`, for `_parse`. A read in the loop of `_parse` would have
    the type `int | None | Unknown`, because the checker does not find the type of the places that
    the loop assigns."""
    return state.lookbehindgroups


def _digits(source: Tokenizer) -> str:
    """The digits at the position of `source`, which it skips. A function of its own, because
    the checker gives up on the type of a string that grows in the loop of `_parse`."""
    digits = ""
    while source.next in DIGITS:
        digits += source.get()
    return digits


def _parse_flags(source: Tokenizer, state: State, char: str) -> tuple[int, int] | None:
    add_flags = 0
    del_flags = 0
    if char != "-":
        while True:
            flag = FLAGS[char]
            if char == "L":
                msg = "bad inline flags: cannot use 'L' flag with a str pattern"
                raise source.error(msg)
            add_flags |= flag
            if (flag & TYPE_FLAGS) and (add_flags & TYPE_FLAGS) != flag:
                msg = "bad inline flags: flags 'a', 'u' and 'L' are incompatible"
                raise source.error(msg)
            char = source.get()
            if not char:
                raise source.error("missing -, : or )")
            if char in ")-:":
                break
            if char not in FLAGS:
                msg = "unknown flag" if char.isalpha() else "missing -, : or )"
                raise source.error(msg, len(char))
    if char == ")":
        state.flags |= add_flags
        return None
    if add_flags & GLOBAL_FLAGS:
        raise source.error("bad inline flags: cannot turn on global flag", 1)
    if char == "-":
        char = source.get()
        if not char:
            raise source.error("missing flag")
        if char not in FLAGS:
            msg = "unknown flag" if char.isalpha() else "missing flag"
            raise source.error(msg, len(char))
        while True:
            flag = FLAGS[char]
            if flag & TYPE_FLAGS:
                msg = "bad inline flags: cannot turn off flags 'a', 'u' and 'L'"
                raise source.error(msg)
            del_flags |= flag
            char = source.get()
            if not char:
                raise source.error("missing :")
            if char == ":":
                break
            if char not in FLAGS:
                msg = "unknown flag" if char.isalpha() else "missing :"
                raise source.error(msg, len(char))
    if del_flags & GLOBAL_FLAGS:
        raise source.error("bad inline flags: cannot turn off global flag", 1)
    if add_flags & del_flags:
        raise source.error("bad inline flags: flag turned on and off", 1)
    return add_flags, del_flags


def fix_flags(flags: int) -> int:
    # Check and fix flags of a str pattern
    if flags & SRE_FLAG_LOCALE:
        raise ValueError("cannot use LOCALE flag with a str pattern")
    if not flags & SRE_FLAG_ASCII:
        flags |= SRE_FLAG_UNICODE
    elif flags & SRE_FLAG_UNICODE:
        raise ValueError("ASCII and UNICODE flags are incompatible")
    return flags


def parse(string: str, flags: int = 0) -> SubPattern:
    # parse 're' pattern into list of (opcode, argument) tuples

    source = Tokenizer(string)

    state = State()
    state.flags = flags

    p = _parse_sub(source, state, flags & SRE_FLAG_VERBOSE != 0, 0)
    p.state.flags = fix_flags(p.state.flags)

    if source.next:
        raise source.error("unbalanced parenthesis")

    for g in p.state.grouprefpos:
        if g >= p.state.groups:
            msg = "invalid group reference %d" % g
            raise PatternError(msg, string, p.state.grouprefpos[g])

    if state.too_large:
        stop_unsupported("a repetition number of 2**30 - 1 or more")

    if flags & SRE_FLAG_DEBUG:
        stop_unsupported("the flag re.DEBUG, which writes the parsed pattern")

    return p


def parse_template(
    source: str, groups: int, groupindex: dict[str, int]
) -> list[str | int]:
    # parse 're' replacement string into list of literals and
    # group references
    s = Tokenizer(source)
    result: list[str | int] = []
    literal: list[str] = []

    def addliteral() -> None:
        result.append("".join(literal))
        literal.clear()

    def addgroup(index: int, pos: int) -> None:
        if index > groups:
            raise s.error("invalid group reference %d" % index, pos)
        addliteral()
        result.append(index)

    while True:
        this = s.get()
        if not this:
            break  # end of replacement string
        if this[0] == "\\":
            # group
            c = this[1]
            if c == "g":
                if not s.match("<"):
                    raise s.error("missing <")
                name = s.getuntil(">", "group name")
                if not (name.isdecimal() and name.isascii()):
                    s.checkgroupname(name, 1)
                    found = groupindex.get(name)
                    if found is None:
                        raise IndexError("unknown group name %r" % name)
                    index = found
                else:
                    if _at_least(name, _MAXGROUPS_DIGITS):
                        msg = "invalid group reference %s" % name.lstrip("0")
                        raise s.error(msg, len(name) + 1)
                    index = int(name)
                addgroup(index, len(name) + 1)
            elif c == "0":
                if s.next in OCTDIGITS:
                    this += s.get()
                    if s.next in OCTDIGITS:
                        this += s.get()
                literal.append(chr(int(this[1:], 8) & 0xFF))
            elif c in DIGITS:
                isoctal = False
                if s.next in DIGITS:
                    this += s.get()
                    if c in OCTDIGITS and this[2] in OCTDIGITS and s.next in OCTDIGITS:
                        this += s.get()
                        isoctal = True
                        value = int(this[1:], 8)
                        if value > 0o377:
                            raise s.error(
                                "octal escape value %s outside of range 0-0o377" % this,
                                len(this),
                            )
                        literal.append(chr(value))
                if not isoctal:
                    addgroup(int(this[1:]), len(this) - 1)
            else:
                code = ESCAPES.get(this)
                if code is not None:
                    this = chr(code.a)
                elif c in ASCIILETTERS:
                    raise s.error("bad escape %s" % this, len(this))
                literal.append(this)
        else:
            literal.append(this)
    addliteral()
    return result
