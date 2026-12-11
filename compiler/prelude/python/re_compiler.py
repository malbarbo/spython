"""The compiler of the regular expressions, `re/_compiler.py` of CPython 3.13.5 with types, in the
same order, together with the functions of `_sre` that it calls.

The code is an array of words of 32 bits, as the `CODESIZE` of CPython on Linux. The widths of
`getwidth` are `float`s, and the code writes one in two halves of 16 bits, because `MAXCODE` does
not fit in an `int`. The disassembler of `re.DEBUG` is out."""

from typing import Callable  # noqa: UP035

from __spython_prelude__.arrays import resized
from __spython_prelude__.intrinsics import (
    I32,
    Array,
    array_len,
    array_new,
    array_set,
    i32,
    lower_at,
    stop,
    upper_at,
)
from __spython_prelude__.re_casefix import _EXTRA_CASES
from __spython_prelude__.re_constants import (
    ANY,
    ANY_ALL,
    ASSERT,
    ASSERT_NOT,
    AT,
    AT_LOCALE,
    AT_MULTILINE,
    AT_UNICODE,
    ATOMIC_GROUP,
    BIGCHARSET,
    BRANCH,
    CATEGORY,
    CH_LOCALE,
    CH_UNICODE,
    CHARSET,
    FAILURE,
    GROUPREF,
    GROUPREF_EXISTS,
    GROUPREF_IGNORE,
    GROUPREF_LOC_IGNORE,
    GROUPREF_UNI_IGNORE,
    IN,
    IN_IGNORE,
    IN_LOC_IGNORE,
    IN_UNI_IGNORE,
    INFO,
    JUMP,
    LITERAL,
    MARK,
    MAX_REPEAT,
    MAX_UNTIL,
    MAXREPEAT,
    MIN_REPEAT,
    MIN_REPEAT_ONE,
    MIN_UNTIL,
    NEGATE,
    NOT_LITERAL,
    OP_IGNORE,
    OP_LOCALE_IGNORE,
    OP_UNICODE_IGNORE,
    POSSESSIVE_REPEAT,
    POSSESSIVE_REPEAT_ONE,
    RANGE,
    RANGE_UNI_IGNORE,
    REPEAT,
    REPEAT_ONE,
    SRE_FLAG_DOTALL,
    SRE_FLAG_IGNORECASE,
    SRE_FLAG_LOCALE,
    SRE_FLAG_MULTILINE,
    SRE_FLAG_UNICODE,
    SRE_INFO_CHARSET,
    SRE_INFO_LITERAL,
    SRE_INFO_PREFIX,
    SUBPATTERN,
    SUCCESS,
    PatternError,
)
from __spython_prelude__.re_parser import TYPE_FLAGS, Item, SubPattern, parse


class Code:
    """The words of a compiled pattern, which grow at the end."""

    words: Array[I32]
    length: int

    def __init__(self) -> None:
        words: Array[I32] = array_new(64)
        self.words = words
        self.length = 0

    def append(self, word: I32) -> None:
        if self.length == array_len(self.words):
            self.words = resized(self.words, 2 * self.length)
        array_set(self.words, self.length, word)
        self.length += 1

    def emit(self, n: int) -> None:
        """Appends `n`, which is not negative, as a word."""
        self.append(i32(n))

    def __len__(self) -> int:
        return self.length

    def __setitem__(self, index: int, n: int) -> None:
        array_set(self.words, index, i32(n))


class Compiled:
    """What `_sre.compile` takes: the flags, the code, the number of groups, the group of each
    name and the name of each group."""

    flags: int
    code: Code
    groups: int
    groupindex: dict[str, int]
    indexgroup: list[str | None]

    def __init__(
        self,
        flags: int,
        code: Code,
        groups: int,
        groupindex: dict[str, int],
        indexgroup: list[str | None],
    ) -> None:
        self.flags = flags
        self.code = code
        self.groups = groups
        self.groupindex = groupindex
        self.indexgroup = indexgroup


def ascii_iscased(ch: int) -> bool:
    return ch < 128 and (ord("a") <= ch <= ord("z") or ord("A") <= ch <= ord("Z"))


def ascii_tolower(ch: int) -> int:
    return ch + 32 if ord("A") <= ch <= ord("Z") else ch


def unicode_iscased(ch: int) -> bool:
    return ch != lower_at(ch, 0) or ch != upper_at(ch, 0)


def unicode_tolower(ch: int) -> int:
    return lower_at(ch, 0)


_LITERAL_CODES = {LITERAL, NOT_LITERAL}
_SUCCESS_CODES = {SUCCESS, FAILURE}
_ASSERT_CODES = {ASSERT, ASSERT_NOT}
_UNIT_CODES = _LITERAL_CODES | {ANY, IN}

_REPEATING_CODES = {
    MIN_REPEAT: (REPEAT, MIN_UNTIL, MIN_REPEAT_ONE),
    MAX_REPEAT: (REPEAT, MAX_UNTIL, REPEAT_ONE),
    POSSESSIVE_REPEAT: (POSSESSIVE_REPEAT, SUCCESS, POSSESSIVE_REPEAT_ONE),
}


def _combine_flags(flags: int, add_flags: int, del_flags: int) -> int:
    if add_flags & TYPE_FLAGS:
        flags &= ~TYPE_FLAGS
    return (flags | add_flags) & ~del_flags


def _emit_count(code: Code, n: int) -> None:
    """Appends `n`, the minimum or the maximum of a repeat, with the `MAXREPEAT` of CPython for
    `MAXREPEAT`."""
    code.append(i32(0xFFFFFFFF) if n == MAXREPEAT else i32(n))


def _emit_width(code: Code, width: float) -> None:
    """Appends `width`, a whole number from 0 to `MAXCODE`."""
    high = int(width / 65536)
    code.append(i32(high) << i32(16) | i32(int(width - high * 65536.0)))


def _compile(code: Code, pattern: list[Item], flags: int) -> None:
    # internal: compile a (sub)pattern
    iscased: Callable[[int], bool] | None = None
    tolower: Callable[[int], int] | None = None
    fixes: dict[int, tuple[int, ...]] | None = None
    if flags & SRE_FLAG_IGNORECASE and not flags & SRE_FLAG_LOCALE:
        if flags & SRE_FLAG_UNICODE:
            iscased = unicode_iscased
            tolower = unicode_tolower
            fixes = _EXTRA_CASES
        else:
            iscased = ascii_iscased
            tolower = ascii_tolower
    for item in pattern:
        op = item.op
        av = item.a
        if op in _LITERAL_CODES:
            if not flags & SRE_FLAG_IGNORECASE:
                code.emit(op)
                code.emit(av)
            elif flags & SRE_FLAG_LOCALE or iscased is None or tolower is None:
                code.emit(OP_LOCALE_IGNORE[op])
                code.emit(av)
            elif not iscased(av):
                code.emit(op)
                code.emit(av)
            else:
                lo = tolower(av)
                if fixes is None:  # ascii
                    code.emit(OP_IGNORE[op])
                    code.emit(lo)
                elif lo not in fixes:
                    code.emit(OP_UNICODE_IGNORE[op])
                    code.emit(lo)
                else:
                    code.emit(IN_UNI_IGNORE)
                    skip = len(code)
                    code.emit(0)
                    if op == NOT_LITERAL:
                        code.emit(NEGATE)
                    for k in (lo,) + fixes[lo]:
                        code.emit(LITERAL)
                        code.emit(k)
                    code.emit(FAILURE)
                    code[skip] = len(code) - skip
        elif op == IN:
            charset, hascased = _optimize_charset(item.items, iscased, tolower, fixes)
            if flags & SRE_FLAG_IGNORECASE and flags & SRE_FLAG_LOCALE:
                code.emit(IN_LOC_IGNORE)
            elif not hascased:
                code.emit(IN)
            elif fixes is None:  # ascii
                code.emit(IN_IGNORE)
            else:
                code.emit(IN_UNI_IGNORE)
            skip = len(code)
            code.emit(0)
            _compile_charset(charset, flags, code)
            code[skip] = len(code) - skip
        elif op == ANY:
            if flags & SRE_FLAG_DOTALL:
                code.emit(ANY_ALL)
            else:
                code.emit(ANY)
        elif op in _REPEATING_CODES:
            codes = _REPEATING_CODES[op]
            if _simple(item.sub):
                code.emit(codes[2])
                skip = len(code)
                code.emit(0)
                _emit_count(code, item.a)
                _emit_count(code, item.b)
                _compile(code, item.sub.data, flags)
                code.emit(SUCCESS)
                code[skip] = len(code) - skip
            else:
                code.emit(codes[0])
                skip = len(code)
                code.emit(0)
                _emit_count(code, item.a)
                _emit_count(code, item.b)
                _compile(code, item.sub.data, flags)
                code[skip] = len(code) - skip
                code.emit(codes[1])
        elif op == SUBPATTERN:
            group = item.a
            if group != -1:
                code.emit(MARK)
                code.emit((group - 1) * 2)
            # _compile_info(code, p, _combine_flags(flags, add_flags, del_flags))
            _compile(code, item.sub.data, _combine_flags(flags, item.b, item.c))
            if group != -1:
                code.emit(MARK)
                code.emit((group - 1) * 2 + 1)
        elif op == ATOMIC_GROUP:
            # Atomic Groups are handled by starting with an Atomic
            # Group op code, then putting in the atomic group pattern
            # and finally a success op code to tell any repeat
            # operations within the Atomic Group to stop eating and
            # pop their stack if they reach it
            code.emit(ATOMIC_GROUP)
            skip = len(code)
            code.emit(0)
            _compile(code, item.sub.data, flags)
            code.emit(SUCCESS)
            code[skip] = len(code) - skip
        elif op in _SUCCESS_CODES:
            code.emit(op)
        elif op in _ASSERT_CODES:
            code.emit(op)
            skip = len(code)
            code.emit(0)
            if av >= 0:
                code.emit(0)  # look ahead
            else:
                lo, hi = item.sub.getwidth()
                if lo > MAXCODE:
                    raise PatternError("looks too much behind")
                if lo != hi:
                    raise PatternError("look-behind requires fixed-width pattern")
                _emit_width(code, lo)  # look behind
            _compile(code, item.sub.data, flags)
            code.emit(SUCCESS)
            code[skip] = len(code) - skip
        elif op == AT:
            code.emit(op)
            if flags & SRE_FLAG_MULTILINE:
                av = AT_MULTILINE.get(av, av)
            if flags & SRE_FLAG_LOCALE:
                av = AT_LOCALE.get(av, av)
            elif flags & SRE_FLAG_UNICODE:
                av = AT_UNICODE.get(av, av)
            code.emit(av)
        elif op == BRANCH:
            code.emit(op)
            tail: list[int] = []
            for sub in item.subs:
                skip = len(code)
                code.emit(0)
                # _compile_info(code, av, flags)
                _compile(code, sub.data, flags)
                code.emit(JUMP)
                tail.append(len(code))
                code.emit(0)
                code[skip] = len(code) - skip
            code.emit(FAILURE)  # end of branch
            for t in tail:
                code[t] = len(code) - t
        elif op == CATEGORY:
            code.emit(op)
            if flags & SRE_FLAG_LOCALE:
                av = CH_LOCALE[av]
            elif flags & SRE_FLAG_UNICODE:
                av = CH_UNICODE[av]
            code.emit(av)
        elif op == GROUPREF:
            if not flags & SRE_FLAG_IGNORECASE:
                code.emit(op)
            elif flags & SRE_FLAG_LOCALE:
                code.emit(GROUPREF_LOC_IGNORE)
            elif fixes is None:  # ascii
                code.emit(GROUPREF_IGNORE)
            else:
                code.emit(GROUPREF_UNI_IGNORE)
            code.emit(av - 1)
        elif op == GROUPREF_EXISTS:
            code.emit(op)
            code.emit(av - 1)
            skipyes = len(code)
            code.emit(0)
            _compile(code, item.subs[0].data, flags)
            if len(item.subs) == 2 and item.subs[1]:
                code.emit(JUMP)
                skipno = len(code)
                code.emit(0)
                code[skipyes] = len(code) - skipyes + 1
                _compile(code, item.subs[1].data, flags)
                code[skipno] = len(code) - skipno
            else:
                code[skipyes] = len(code) - skipyes + 1
        else:
            stop("an unsupported operation in a pattern")


def _compile_charset(charset: list[Item], flags: int, code: Code) -> None:
    # compile charset subprogram
    for item in charset:
        op = item.op
        code.emit(op)
        if op == NEGATE:
            pass
        elif op == LITERAL:
            code.emit(item.a)
        elif op == RANGE or op == RANGE_UNI_IGNORE:
            code.emit(item.a)
            code.emit(item.b)
        elif op == CHARSET:
            _mk_bitmap(code, item.bits)
        elif op == BIGCHARSET:
            code.emit(len(item.bits) // 256)
            _bytes_to_codes(code, item.blocks)
            _mk_bitmap(code, item.bits)
        elif op == CATEGORY:
            if flags & SRE_FLAG_LOCALE:
                code.emit(CH_LOCALE[item.a])
            elif flags & SRE_FLAG_UNICODE:
                code.emit(CH_UNICODE[item.a])
            else:
                code.emit(item.a)
        else:
            stop("an unsupported set operation in a pattern")
    code.emit(FAILURE)


def _optimize_charset(
    charset: list[Item],
    iscased: Callable[[int], bool] | None = None,
    fixup: Callable[[int], int] | None = None,
    fixes: dict[int, tuple[int, ...]] | None = None,
) -> tuple[list[Item], bool]:
    # internal: optimize character set
    out: list[Item] = []
    tail: list[Item] = []
    charmap = [False] * 256
    hascased = False
    for item in charset:
        op = item.op
        av = item.a
        while True:
            try:
                if op == LITERAL:
                    if (
                        fixup is not None and iscased is not None
                    ):  # IGNORECASE and not LOCALE
                        av = fixup(av)
                        charmap[av] = True
                        if fixes is not None and av in fixes:
                            for k in fixes[av]:
                                charmap[k] = True
                        if not hascased and iscased(av):
                            hascased = True
                    else:
                        charmap[av] = True
                elif op == RANGE:
                    r = range(av, item.b + 1)
                    if (
                        fixup is not None and iscased is not None
                    ):  # IGNORECASE and not LOCALE
                        if fixes is not None:
                            for i in map(fixup, r):
                                charmap[i] = True
                                if i in fixes:
                                    for k in fixes[i]:
                                        charmap[k] = True
                        else:
                            for i in map(fixup, r):
                                charmap[i] = True
                        if not hascased:
                            hascased = any(map(iscased, r))
                    else:
                        for i in r:
                            charmap[i] = True
                elif op == NEGATE:
                    out.append(item)
                else:
                    tail.append(item)
            except IndexError:
                if len(charmap) == 256:
                    # character set contains non-UCS1 character codes
                    charmap += [False] * 0xFF00
                    continue
                # Character set contains non-BMP character codes.
                # For range, all BMP characters in the range are already
                # proceeded.
                if (
                    fixup is not None and iscased is not None
                ):  # IGNORECASE and not LOCALE
                    # For now, IN_UNI_IGNORE+LITERAL and
                    # IN_UNI_IGNORE+RANGE_UNI_IGNORE work for all non-BMP
                    # characters, because two characters (at least one of
                    # which is not in the BMP) match case-insensitively
                    # if and only if:
                    # 1) c1.lower() == c2.lower()
                    # 2) c1.lower() == c2 or c1.lower().upper() == c2
                    # Also, both c.lower() and c.lower().upper() are single
                    # characters for every non-BMP character.
                    if op == RANGE:
                        if fixes is not None:  # not ASCII
                            op = RANGE_UNI_IGNORE
                        hascased = True
                    else:
                        if not hascased and iscased(av):
                            hascased = True
                tail.append(Item(op, av, item.b))
            break

    # compress character map
    runs: list[tuple[int, int]] = []
    many = False
    q = 0
    while True:
        p = _find(charmap, True, q)
        if p < 0:
            break
        if len(runs) >= 2:
            many = True
            break
        q = _find(charmap, False, p)
        if q < 0:
            runs.append((p, len(charmap)))
            break
        runs.append((p, q))
    if not many:
        # use literal/range
        for p, q in runs:
            if q - p == 1:
                out.append(Item(LITERAL, p))
            else:
                out.append(Item(RANGE, p, q - 1))
        out += tail
        # if the case was changed or new representation is more compact
        if hascased or len(out) < len(charset):
            return out, hascased
        # else original character set is good enough
        return charset, hascased

    # use bitmap
    if len(charmap) == 256:
        bitmap = Item(CHARSET)
        bitmap.bits = charmap
        out.append(bitmap)
        out += tail
        return out, hascased

    # To represent a big charset, first a bitmap of all characters in the
    # set is constructed. Then, this bitmap is sliced into chunks of 256
    # characters, duplicate chunks are eliminated, and each chunk is
    # given a number. In the compiled expression, the charset is
    # represented by a 32-bit word sequence, consisting of one word for
    # the number of different chunks, a sequence of 256 bytes (64 words)
    # of chunk numbers indexed by their original chunk position, and a
    # sequence of 256-bit chunks (8 words each).

    # Compression is normally good: in a typical charset, large ranges of
    # Unicode will be either completely excluded (e.g. if only cyrillic
    # letters are to be matched), or completely included (e.g. if large
    # subranges of Kanji match). These ranges will be represented by
    # chunks of all one-bits or all zero-bits.

    # Matching can be also done efficiently: the more significant byte of
    # the Unicode character is an index into the chunk number, and the
    # less significant byte is a bit index in the chunk (just like the
    # CHARSET matching).

    comps: dict[tuple[bool, ...], int] = {}
    mapping = [0] * 256
    block = 0
    data: list[bool] = []
    for i in range(0, 65536, 256):
        chunk = charmap[i : i + 256]
        key = tuple(chunk)
        if key in comps:
            mapping[i // 256] = comps[key]
        else:
            mapping[i // 256] = block
            comps[key] = block
            block += 1
            data += chunk
    bigcharset = Item(BIGCHARSET)
    bigcharset.bits = data
    bigcharset.blocks = mapping
    out.append(bigcharset)
    out += tail
    return out, hascased


def _find(charmap: list[bool], value: bool, start: int) -> int:
    """The index of the first item from `start` that is `value`, or -1, as `find` of a
    `bytearray`."""
    for i in range(start, len(charmap)):
        if charmap[i] == value:
            return i
    return -1


_CODEBITS = 32
MAXCODE = 4294967295.0


def _mk_bitmap(code: Code, bits: list[bool]) -> None:
    """Appends `bits` in words, the first bit as the lowest bit of the first word."""
    for i in range(0, len(bits), _CODEBITS):
        word = i32(0)
        for j in range(_CODEBITS):
            if bits[i + j]:
                word = word | i32(1) << i32(j)
        code.append(word)


def _bytes_to_codes(code: Code, b: list[int]) -> None:
    """Appends the bytes `b` in words of four, in the order of a little-endian machine."""
    for i in range(0, len(b), 4):
        code.append(
            i32(b[i])
            | i32(b[i + 1]) << i32(8)
            | i32(b[i + 2]) << i32(16)
            | i32(b[i + 3]) << i32(24)
        )


def _simple(p: SubPattern) -> bool:
    # check if this subpattern is a "simple" operator
    if len(p) != 1:
        return False
    item = p[0]
    if item.op == SUBPATTERN:
        return item.a == -1 and _simple(item.sub)
    return item.op in _UNIT_CODES


def _generate_overlap_table(prefix: list[int]) -> list[int]:
    """
    Generate an overlap table for the following prefix.
    An overlap table is a table of the same size as the prefix which
    informs about the potential self-overlap for each index in the prefix:
    - if overlap[i] == 0, prefix[i:] can't overlap prefix[0:...]
    - if overlap[i] == k with 0 < k <= i, prefix[i-k+1:i+1] overlaps with
      prefix[0:k]
    """
    table = [0] * len(prefix)
    for i in range(1, len(prefix)):
        idx = table[i - 1]
        while prefix[i] != prefix[idx]:
            if idx == 0:
                table[i] = 0
                break
            idx = table[idx - 1]
        else:
            table[i] = idx + 1
    return table


def _get_iscased(flags: int) -> Callable[[int], bool] | None:
    if not flags & SRE_FLAG_IGNORECASE:
        return None
    elif flags & SRE_FLAG_UNICODE:
        return unicode_iscased
    else:
        return ascii_iscased


def _get_literal_prefix(
    pattern: SubPattern, flags: int
) -> tuple[list[int], int | None, bool]:
    # look for literal prefix
    prefix: list[int] = []
    prefix_skip: int | None = None
    iscased = _get_iscased(flags)
    for item in pattern.data:
        if item.op == LITERAL:
            if iscased is not None and iscased(item.a):
                break
            prefix.append(item.a)
        elif item.op == SUBPATTERN:
            flags1 = _combine_flags(flags, item.b, item.c)
            if flags1 & SRE_FLAG_IGNORECASE and flags1 & SRE_FLAG_LOCALE:
                break
            prefix1, prefix_skip1, got_all = _get_literal_prefix(item.sub, flags1)
            if prefix_skip is None:
                if item.a != -1:
                    prefix_skip = len(prefix)
                elif prefix_skip1 is not None:
                    prefix_skip = len(prefix) + prefix_skip1
            prefix.extend(prefix1)
            if not got_all:
                break
        else:
            break
    else:
        return prefix, prefix_skip, True
    return prefix, prefix_skip, False


def _get_charset_prefix(pattern: SubPattern, flags: int) -> list[Item]:
    """The items of the set of the first character of `pattern`, and none where CPython gives
    `None`."""
    while True:
        if not pattern.data:
            return []
        item = pattern.data[0]
        if item.op != SUBPATTERN:
            break
        pattern = item.sub
        flags = _combine_flags(flags, item.b, item.c)
        if flags & SRE_FLAG_IGNORECASE and flags & SRE_FLAG_LOCALE:
            return []

    iscased = _get_iscased(flags)
    if item.op == LITERAL:
        if iscased is not None and iscased(item.a):
            return []
        return [item]
    elif item.op == BRANCH:
        charset: list[Item] = []
        for p in item.subs:
            if not p:
                return []
            first = p[0]
            if first.op == LITERAL and not (iscased is not None and iscased(first.a)):
                charset.append(first)
            else:
                return []
        return charset
    elif item.op == IN:
        charset = item.items
        if iscased is not None:
            for c in charset:
                if c.op == LITERAL:
                    if iscased(c.a):
                        return []
                elif c.op == RANGE:
                    if c.b > 0xFFFF:
                        return []
                    if any(map(iscased, range(c.a, c.b + 1))):
                        return []
        return charset
    return []


def _compile_info(code: Code, pattern: SubPattern, flags: int) -> None:
    # internal: compile an info block.  in the current version,
    # this contains min/max pattern width, and an optional literal
    # prefix or a character map
    lo, hi = pattern.getwidth()
    if hi > MAXCODE:
        hi = MAXCODE
    if lo == 0:
        code.emit(INFO)
        code.emit(4)
        code.emit(0)
        _emit_width(code, lo)
        _emit_width(code, hi)
        return
    # look for a literal prefix
    prefix: list[int] = []
    prefix_skip: int | None = 0
    got_all = False
    charset: list[Item] = []  # not used
    if not (flags & SRE_FLAG_IGNORECASE and flags & SRE_FLAG_LOCALE):
        # look for literal prefix
        prefix, prefix_skip, got_all = _get_literal_prefix(pattern, flags)
        # if no prefix, look for charset prefix
        if not prefix:
            charset = _get_charset_prefix(pattern, flags)
    # add an info block
    code.emit(INFO)
    skip = len(code)
    code.emit(0)
    # literal flag
    mask = 0
    if prefix:
        mask = SRE_INFO_PREFIX
        if prefix_skip is None and got_all:
            mask = mask | SRE_INFO_LITERAL
    elif charset:
        mask = mask | SRE_INFO_CHARSET
    code.emit(mask)
    # pattern length
    if lo < MAXCODE:
        _emit_width(code, lo)
    else:
        _emit_width(code, MAXCODE)
    _emit_width(code, hi)
    # add literal prefix
    if prefix:
        code.emit(len(prefix))  # length
        if prefix_skip is None:
            prefix_skip = len(prefix)
        code.emit(prefix_skip)  # skip
        for c in prefix:
            code.emit(c)
        # generate overlap table
        for c in _generate_overlap_table(prefix):
            code.emit(c)
    elif charset:
        charset, _ = _optimize_charset(charset)
        _compile_charset(charset, flags, code)
    code[skip] = len(code) - skip


def _code(p: SubPattern, flags: int) -> Code:
    flags = p.state.flags | flags
    code = Code()

    # compile info block
    _compile_info(code, p, flags)

    # compile the pattern
    _compile(code, p.data, flags)

    code.emit(SUCCESS)

    return code


def compile(p: str, flags: int = 0) -> Compiled:
    # internal: convert pattern list to internal format

    parsed = parse(p, flags)

    code = _code(parsed, flags)

    # map in either direction
    groupindex = parsed.state.groupdict
    indexgroup: list[str | None] = [None] * parsed.state.groups
    for k, i in groupindex.items():
        indexgroup[i] = k

    return Compiled(
        flags | parsed.state.flags,
        code,
        parsed.state.groups - 1,
        groupindex,
        indexgroup,
    )
