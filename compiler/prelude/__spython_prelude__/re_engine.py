"""The engine of the regular expressions, `_sre/sre_lib.h` of CPython 3.13.5 in Python, together
with the parts of `sre.c` that it calls.

`_match` keeps the contexts of `SRE(match)` on a stack of its own, as the original does, so a long
text needs no deep recursion. A position is the index of a code point, and -1 stands for `NULL`.
A word of the code turns into an `int` by `i32_int`. The bits of a charset stay `I32`s, and
`u32_int` reads the two widths that may pass 2^31. The word of the `MAXREPEAT` of CPython is
`_UNBOUNDED` here, and the engine compares it by equality before any other test, as the original
does. Only a pattern of `bytes` takes `re.LOCALE`, and the compiler has no `bytes`, so the
operations of the locale stop the program."""

from __spython_prelude__.arrays import resized
from __spython_prelude__.int import is_ascii_digit, is_ascii_space
from __spython_prelude__.intrinsics import (
    I32,
    Array,
    array_copy,
    array_get,
    array_len,
    array_new,
    array_set,
    code_point,
    i32,
    i32_int,
    i32_lt_u,
    is_decimal,
    stop,
    stop_unsupported,
    upper_at,
)
from __spython_prelude__.re_compiler import ascii_tolower, unicode_tolower
from __spython_prelude__.re_constants import (
    ANY,
    ANY_ALL,
    ASSERT,
    ASSERT_NOT,
    AT,
    AT_BEGINNING,
    AT_BEGINNING_LINE,
    AT_BEGINNING_STRING,
    AT_BOUNDARY,
    AT_END,
    AT_END_LINE,
    AT_END_STRING,
    AT_NON_BOUNDARY,
    AT_UNI_BOUNDARY,
    AT_UNI_NON_BOUNDARY,
    ATOMIC_GROUP,
    BIGCHARSET,
    BRANCH,
    CATEGORY,
    CATEGORY_DIGIT,
    CATEGORY_LINEBREAK,
    CATEGORY_NOT_DIGIT,
    CATEGORY_NOT_LINEBREAK,
    CATEGORY_NOT_SPACE,
    CATEGORY_NOT_WORD,
    CATEGORY_SPACE,
    CATEGORY_UNI_DIGIT,
    CATEGORY_UNI_LINEBREAK,
    CATEGORY_UNI_NOT_DIGIT,
    CATEGORY_UNI_NOT_LINEBREAK,
    CATEGORY_UNI_NOT_SPACE,
    CATEGORY_UNI_NOT_WORD,
    CATEGORY_UNI_SPACE,
    CATEGORY_UNI_WORD,
    CATEGORY_WORD,
    CHARSET,
    FAILURE,
    GROUPREF,
    GROUPREF_EXISTS,
    GROUPREF_IGNORE,
    GROUPREF_UNI_IGNORE,
    IN,
    IN_IGNORE,
    IN_UNI_IGNORE,
    INFO,
    JUMP,
    LITERAL,
    LITERAL_IGNORE,
    LITERAL_UNI_IGNORE,
    MARK,
    MAX_UNTIL,
    MIN_REPEAT_ONE,
    MIN_UNTIL,
    NEGATE,
    NOT_LITERAL,
    NOT_LITERAL_IGNORE,
    NOT_LITERAL_UNI_IGNORE,
    POSSESSIVE_REPEAT,
    POSSESSIVE_REPEAT_ONE,
    RANGE,
    RANGE_UNI_IGNORE,
    REPEAT,
    REPEAT_ONE,
    SRE_INFO_CHARSET,
    SRE_INFO_LITERAL,
    SRE_INFO_PREFIX,
    SUCCESS,
)
from __spython_prelude__.str import is_alnum, is_line_break, is_space

# The word of the `MAXREPEAT` of CPython, the maximum of a repeat without one, as `i32_int` reads it.
_UNBOUNDED = -1

_LARGEST_INT = 1073741823


class State:
    """`SRE_STATE` of CPython: the text, the bounds, the marks and the stacks of one match. The
    stacks start empty and grow on their first push, as in `state_init`."""

    code: Array[I32]
    string: str
    start: int
    end: int
    pos: int
    endpos: int
    ptr: int
    marks: Array[int]
    lastmark: int
    lastindex: int
    repeat: int
    match_all: bool
    must_advance: bool
    # The pool of `SRE_REPEAT`, whose items live and die in the order of a stack.
    rep_count: Array[int]
    rep_pattern: Array[int]
    rep_last_ptr: Array[int]
    rep_prev: Array[int]
    reps: int
    # The contexts of `_match` that wait for an inner context, `_CONTEXT` ints each.
    contexts: Array[int]
    depth: int
    # The marks and the last positions that `MARK_PUSH` and `LAST_PTR_PUSH` save.
    data: Array[int]
    data_top: int

    def __init__(
        self, code: Array[I32], groups: int, string: str, start: int, end: int
    ) -> None:
        """`state_init`, for a pattern with `groups` groups besides the whole match."""
        self.code = code
        self.string = string
        length = len(string)
        if start < 0:
            start = 0
        elif start > length:
            start = length
        if end < 0:
            end = 0
        elif end > length:
            end = length
        self.start = start
        self.end = end
        self.pos = start
        self.endpos = end
        self.ptr = start
        marks: Array[int] = array_new(groups * 2)
        self.marks = marks
        self.lastmark = -1
        self.lastindex = -1
        self.repeat = -1
        self.match_all = False
        self.must_advance = False
        rep_count: Array[int] = array_new(0)
        self.rep_count = rep_count
        rep_pattern: Array[int] = array_new(0)
        self.rep_pattern = rep_pattern
        rep_last_ptr: Array[int] = array_new(0)
        self.rep_last_ptr = rep_last_ptr
        rep_prev: Array[int] = array_new(0)
        self.rep_prev = rep_prev
        self.reps = 0
        contexts: Array[int] = array_new(0)
        self.contexts = contexts
        self.depth = 0
        data: Array[int] = array_new(0)
        self.data = data
        self.data_top = 0


def reset(state: State) -> None:
    """`state_reset`."""
    state.lastmark = -1
    state.lastindex = -1
    state.repeat = -1
    state.data_top = 0


def match(state: State) -> bool:
    """`pattern_match`: Returns `True` if the pattern matches at `state.start`, `False`
    otherwise. `state.ptr` is then the end of the match."""
    state.ptr = state.start
    return _match(state, 0, True)


def search(state: State) -> bool:
    """`SRE(search)`: Returns `True` if the pattern matches at a position from `state.start`,
    `False` otherwise. `state.start` and `state.ptr` are then the bounds of the match."""
    code = state.code
    string = state.string
    ptr = state.start
    end = state.end
    flags = 0
    prefix_len = 0
    prefix_skip = 0
    prefix = 0
    overlap = 0
    charset = -1

    if ptr > end:
        return False

    pattern = 0
    if _word(code, 0) == INFO:
        flags = _word(code, 2)
        least = u32_int(code, 3)
        if least != 0 and end - ptr < least:
            return False
        if least > 1:
            end -= least - 1
            end = max(ptr, end)
        if flags & SRE_INFO_PREFIX:
            prefix_len = _word(code, 5)
            prefix_skip = _word(code, 6)
            prefix = 7
            overlap = prefix + prefix_len - 1
        elif flags & SRE_INFO_CHARSET:
            charset = 5
        pattern = 1 + _word(code, 1)

    if prefix_len == 1:
        c = _word(code, prefix)
        end = state.end
        state.must_advance = False
        while ptr < end:
            while code_point(string, ptr) != c:
                ptr += 1
                if ptr >= end:
                    return False
            state.start = ptr
            state.ptr = ptr + prefix_skip
            if flags & SRE_INFO_LITERAL:
                return True
            if _match(state, pattern + 2 * prefix_skip, False):
                return True
            ptr += 1
            state.lastmark = -1
            state.lastindex = -1
        return False

    if prefix_len > 1:
        end = state.end
        if prefix_len > end - ptr:
            return False
        while ptr < end:
            c = _word(code, prefix)
            while True:
                x = code_point(string, ptr)
                ptr += 1
                if x == c:
                    break
                if ptr >= end:
                    return False
            if ptr >= end:
                return False

            i = 1
            state.must_advance = False
            while True:
                if code_point(string, ptr) == _word(code, prefix + i):
                    i += 1
                    if i != prefix_len:
                        ptr += 1
                        if ptr >= end:
                            return False
                        continue
                    state.start = ptr - (prefix_len - 1)
                    state.ptr = ptr - (prefix_len - prefix_skip - 1)
                    if flags & SRE_INFO_LITERAL:
                        return True
                    if _match(state, pattern + 2 * prefix_skip, False):
                        return True
                    ptr += 1
                    if ptr >= end:
                        return False
                    state.lastmark = -1
                    state.lastindex = -1
                i = _word(code, overlap + i)
                if i == 0:
                    break
        return False

    if charset != -1:
        end = state.end
        state.must_advance = False
        while True:
            while ptr < end and not _charset(code, charset, code_point(string, ptr)):
                ptr += 1
            if ptr >= end:
                return False
            state.start = ptr
            state.ptr = ptr
            if _match(state, pattern, False):
                return True
            ptr += 1
            state.lastmark = -1
            state.lastindex = -1

    state.start = ptr
    state.ptr = ptr
    status = _match(state, pattern, True)
    state.must_advance = False
    if (
        not status
        and _word(code, pattern) == AT
        and (
            _word(code, pattern + 1) == AT_BEGINNING
            or _word(code, pattern + 1) == AT_BEGINNING_STRING
        )
    ):
        state.start = end
        state.ptr = end
        return False
    while not status and ptr < end:
        ptr += 1
        state.lastmark = -1
        state.lastindex = -1
        state.start = ptr
        state.ptr = ptr
        status = _match(state, pattern, False)
    return status


def spans(state: State, groups: int) -> list[int]:
    """The start and the end of the match and of each of its `groups` groups, as
    `pattern_new_match` takes them from the marks."""
    result: list[int] = []
    for i in range(groups + 1):
        start, end = span(state, i)
        result.append(start)
        result.append(end)
    return result


def span(state: State, group: int) -> tuple[int, int]:
    """The start and the end of `group` in the match, with 0 for the whole match, and -1 for a
    group without a match."""
    if group == 0:
        return state.start, state.ptr
    j = 2 * (group - 1)
    if j + 1 > state.lastmark:
        return -1, -1
    start = array_get(state.marks, j)
    end = array_get(state.marks, j + 1)
    if start == -1 or end == -1:
        return -1, -1
    if start > end:
        stop("the span of a group of a regular expression is wrong")
    return start, end


def _word(code: Array[I32], index: int) -> int:
    return i32_int(array_get(code, index))


def u32_int(code: Array[I32], index: int) -> int:
    """The word at `index` as a number without a sign, or the largest `int` when it is more,
    which no text reaches."""
    w = array_get(code, index)
    if i32_lt_u(w, i32(_LARGEST_INT)):
        return i32_int(w)
    return _LARGEST_INT


def _bit(code: Array[I32], at: int, c: int) -> bool:
    """Returns `True` if bit `c` of the bitmap at `at` is set, `False` otherwise."""
    word = array_get(code, at + (c >> 5))
    return i32_int((word >> i32(c & 31)) & i32(1)) != 0


def _is_word(ch: int) -> bool:
    return 48 <= ch <= 57 or 65 <= ch <= 90 or 97 <= ch <= 122 or ch == 95


def _uni_is_word(ch: int) -> bool:
    return ch == 95 or is_alnum(ch)


def _at(state: State, ptr: int, at: int) -> bool:
    string = state.string
    end = state.end

    if at == AT_BEGINNING or at == AT_BEGINNING_STRING:
        return ptr == 0

    if at == AT_BEGINNING_LINE:
        return ptr == 0 or code_point(string, ptr - 1) == 10

    if at == AT_END:
        return (end - ptr == 1 and code_point(string, ptr) == 10) or ptr == end

    if at == AT_END_LINE:
        # Past the end of the text, CPython reads the NUL at its end.
        return ptr == end or (ptr < len(string) and code_point(string, ptr) == 10)

    if at == AT_END_STRING:
        return ptr == end

    if at == AT_BOUNDARY or at == AT_NON_BOUNDARY:
        if end == 0:
            return False
        thatp = ptr > 0 and _is_word(code_point(string, ptr - 1))
        thisp = ptr < end and _is_word(code_point(string, ptr))
        return (thisp != thatp) == (at == AT_BOUNDARY)

    if at == AT_UNI_BOUNDARY or at == AT_UNI_NON_BOUNDARY:
        if end == 0:
            return False
        thatp = ptr > 0 and _uni_is_word(code_point(string, ptr - 1))
        thisp = ptr < end and _uni_is_word(code_point(string, ptr))
        return (thisp != thatp) == (at == AT_UNI_BOUNDARY)

    stop_unsupported("a position of the locale in a regular expression")


def _category(category: int, ch: int) -> bool:
    """`sre_category`."""
    if category == CATEGORY_DIGIT:
        return is_ascii_digit(ch)
    if category == CATEGORY_NOT_DIGIT:
        return not is_ascii_digit(ch)
    if category == CATEGORY_SPACE:
        return is_ascii_space(ch)
    if category == CATEGORY_NOT_SPACE:
        return not is_ascii_space(ch)
    if category == CATEGORY_WORD:
        return _is_word(ch)
    if category == CATEGORY_NOT_WORD:
        return not _is_word(ch)
    if category == CATEGORY_LINEBREAK:
        return ch == 10
    if category == CATEGORY_NOT_LINEBREAK:
        return ch != 10

    if category == CATEGORY_UNI_DIGIT:
        return is_decimal(ch)
    if category == CATEGORY_UNI_NOT_DIGIT:
        return not is_decimal(ch)
    if category == CATEGORY_UNI_SPACE:
        return is_space(ch)
    if category == CATEGORY_UNI_NOT_SPACE:
        return not is_space(ch)
    if category == CATEGORY_UNI_WORD:
        return _uni_is_word(ch)
    if category == CATEGORY_UNI_NOT_WORD:
        return not _uni_is_word(ch)
    if category == CATEGORY_UNI_LINEBREAK:
        return is_line_break(ch)
    if category == CATEGORY_UNI_NOT_LINEBREAK:
        return not is_line_break(ch)

    stop_unsupported("a category of the locale in a regular expression")


def _charset(code: Array[I32], at: int, ch: int) -> bool:
    """Returns `True` if `ch` is a member of the set at `at`, `False` otherwise."""
    ok = True

    while True:
        op = _word(code, at)
        at += 1

        if op == FAILURE:
            return not ok

        if op == LITERAL:
            # <LITERAL> <code>
            if ch == _word(code, at):
                return ok
            at += 1

        elif op == CATEGORY:
            # <CATEGORY> <code>
            if _category(_word(code, at), ch):
                return ok
            at += 1

        elif op == CHARSET:
            # <CHARSET> <bitmap>
            if ch < 256 and _bit(code, at, ch):
                return ok
            at += 8

        elif op == RANGE:
            # <RANGE> <lower> <upper>
            if _word(code, at) <= ch <= _word(code, at + 1):
                return ok
            at += 2

        elif op == RANGE_UNI_IGNORE:
            # <RANGE_UNI_IGNORE> <lower> <upper>
            lo = _word(code, at)
            hi = _word(code, at + 1)
            if lo <= ch <= hi:
                return ok
            uch = upper_at(ch, 0)
            if lo <= uch <= hi:
                return ok
            at += 2

        elif op == NEGATE:
            ok = not ok

        elif op == BIGCHARSET:
            # <BIGCHARSET> <blockcount> <256 blockindices> <blocks>
            count = _word(code, at)
            at += 1
            block = -1
            if ch < 0x10000:
                # Four indices of a byte in a word, little-endian.
                k = ch >> 8
                word = array_get(code, at + (k >> 2))
                block = i32_int((word >> i32(8 * (k & 3))) & i32(255))
            at += 64
            if block >= 0 and _bit(code, at + block * 8, ch & 255):
                return ok
            at += count * 8

        else:
            return False


def _count(state: State, pattern: int, maxcount: int) -> int:
    """`SRE(count)`: How many times the item at `pattern` matches from `state.ptr`, up to
    `maxcount`, or with no limit for `_UNBOUNDED`."""
    code = state.code
    string = state.string
    ptr = state.ptr
    end = state.end

    if maxcount != _UNBOUNDED and maxcount < end - ptr:
        end = ptr + maxcount

    op = _word(code, pattern)

    if op == IN:
        while ptr < end and _charset(code, pattern + 2, code_point(string, ptr)):
            ptr += 1

    elif op == ANY:
        while ptr < end and code_point(string, ptr) != 10:
            ptr += 1

    elif op == ANY_ALL:
        ptr = end

    elif op == LITERAL:
        c = _word(code, pattern + 1)
        while ptr < end and code_point(string, ptr) == c:
            ptr += 1

    elif op == LITERAL_IGNORE:
        c = _word(code, pattern + 1)
        while ptr < end and ascii_tolower(code_point(string, ptr)) == c:
            ptr += 1

    elif op == LITERAL_UNI_IGNORE:
        c = _word(code, pattern + 1)
        while ptr < end and unicode_tolower(code_point(string, ptr)) == c:
            ptr += 1

    elif op == NOT_LITERAL:
        c = _word(code, pattern + 1)
        while ptr < end and code_point(string, ptr) != c:
            ptr += 1

    elif op == NOT_LITERAL_IGNORE:
        c = _word(code, pattern + 1)
        while ptr < end and ascii_tolower(code_point(string, ptr)) != c:
            ptr += 1

    elif op == NOT_LITERAL_UNI_IGNORE:
        c = _word(code, pattern + 1)
        while ptr < end and unicode_tolower(code_point(string, ptr)) != c:
            ptr += 1

    else:
        # repeated single character pattern
        while state.ptr < end:
            if not _match(state, pattern, False):
                break
        return state.ptr - ptr

    return ptr - state.ptr


def _mark_push(state: State, lastmark: int) -> None:
    if lastmark >= 0:
        n = lastmark + 1
        _reserve(state, n)
        array_copy(state.data, state.data_top, state.marks, 0, n)
        state.data_top += n


def _mark_pop(state: State, lastmark: int) -> None:
    if lastmark >= 0:
        n = lastmark + 1
        state.data_top -= n
        array_copy(state.marks, 0, state.data, state.data_top, n)


def _mark_pop_keep(state: State, lastmark: int) -> None:
    if lastmark >= 0:
        n = lastmark + 1
        array_copy(state.marks, 0, state.data, state.data_top - n, n)


def _mark_pop_discard(state: State, lastmark: int) -> None:
    if lastmark >= 0:
        state.data_top -= lastmark + 1


def _data_push(state: State, x: int) -> None:
    _reserve(state, 1)
    array_set(state.data, state.data_top, x)
    state.data_top += 1


def _data_pop(state: State) -> int:
    state.data_top -= 1
    return array_get(state.data, state.data_top)


def _group_end(string: str, ptr: int, end: int, p: int, e: int, op: int) -> int:
    """The end of the text at `ptr` that equals the group from `p` to `e` under the case rule
    of `op`, or -1 when none does."""
    if p < e and e - p > end - ptr:
        return -1
    if op == GROUPREF:
        while p < e:
            if code_point(string, ptr) != code_point(string, p):
                return -1
            p += 1
            ptr += 1
    elif op == GROUPREF_IGNORE:
        while p < e:
            a = ascii_tolower(code_point(string, ptr))
            if a != ascii_tolower(code_point(string, p)):
                return -1
            p += 1
            ptr += 1
    else:
        while p < e:
            a = unicode_tolower(code_point(string, ptr))
            if a != unicode_tolower(code_point(string, p)):
                return -1
            p += 1
            ptr += 1
    return ptr


def _reserve(state: State, n: int) -> None:
    """Grows the data stack to hold `n` more ints."""
    size = array_len(state.data)
    if state.data_top + n > size:
        state.data = resized(state.data, max(2 * size, state.data_top + n, 64))


def _repeat_new(state: State, pattern: int) -> int:
    """`repeat_pool_malloc`, with the fields that `REPEAT` gives a new repeat."""
    rep = state.reps
    if rep == array_len(state.rep_count):
        size = max(2 * rep, 4)
        state.rep_count = resized(state.rep_count, size)
        state.rep_pattern = resized(state.rep_pattern, size)
        state.rep_last_ptr = resized(state.rep_last_ptr, size)
        state.rep_prev = resized(state.rep_prev, size)
    array_set(state.rep_count, rep, -1)
    array_set(state.rep_pattern, rep, pattern)
    array_set(state.rep_last_ptr, rep, -1)
    array_set(state.rep_prev, rep, state.repeat)
    state.reps = rep + 1
    return rep


def _save(
    state: State,
    pattern: int,
    ptr: int,
    count: int,
    u: int,
    lastmark: int,
    lastindex: int,
    toplevel: bool,
    jump: int,
) -> None:
    """Pushes the context of `_match` that waits for an inner context."""
    at = state.depth * _CONTEXT
    if at + _CONTEXT > array_len(state.contexts):
        state.contexts = resized(state.contexts, max(2 * at, 16 * _CONTEXT))
    contexts = state.contexts
    array_set(contexts, at, pattern)
    array_set(contexts, at + 1, ptr)
    array_set(contexts, at + 2, count)
    array_set(contexts, at + 3, u)
    array_set(contexts, at + 4, lastmark)
    array_set(contexts, at + 5, lastindex)
    array_set(contexts, at + 6, 1 if toplevel else 0)
    array_set(contexts, at + 7, jump)
    state.depth += 1


_CONTEXT = 8

# The places where a context goes on when its inner context ends, the `jump` of `SRE(match)`, and
# the places inside a loop of an operation, where the original stays in the loop.
_JUMP_NONE = 0
_JUMP_UNTIL_1 = 1
_JUMP_MAX_UNTIL_2 = 2
_JUMP_MAX_UNTIL_3 = 3
_JUMP_MIN_UNTIL_2 = 4
_JUMP_MIN_UNTIL_3 = 5
_JUMP_REPEAT = 6
_JUMP_REPEAT_ONE_1 = 7
_JUMP_REPEAT_ONE_2 = 8
_JUMP_MIN_REPEAT_ONE = 9
_JUMP_BRANCH = 10
_JUMP_ASSERT = 11
_JUMP_ASSERT_NOT = 12
_JUMP_POSS_REPEAT_1 = 13
_JUMP_POSS_REPEAT_2 = 14
_JUMP_ATOMIC_GROUP = 15
_ENTRANCE = 16
_DISPATCH = 17
_EXIT = 18
_BRANCH_NEXT = 19
_REPEAT_ONE_1_NEXT = 20
_REPEAT_ONE_2_NEXT = 21
_MIN_REPEAT_ONE_NEXT = 22
_MAX_UNTIL_TAIL = 23
_POSS_REPEAT_MIN = 24
_POSS_REPEAT_MORE = 25
_POSS_REPEAT_DONE = 26


def _match(state: State, pattern: int, toplevel: bool) -> bool:
    """`SRE(match)`: Returns `True` if the code at `pattern` matches at `state.ptr`, `False`
    otherwise. A match leaves its end in `state.ptr`."""
    code = state.code
    string = state.string
    end = state.end
    base = state.depth
    ret = False

    # The fields of the context that runs. `_save` pushes them, and the end of an inner context
    # pops them.
    ptr = 0
    count = 0
    u = 0
    lastmark = 0
    lastindex = 0
    jump = _JUMP_NONE

    step = _ENTRANCE
    while True:
        if step == _DISPATCH:
            op = _word(code, pattern)
            pattern += 1

            if op == LITERAL:
                # <LITERAL> <code>
                if ptr >= end or code_point(string, ptr) != _word(code, pattern):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == IN:
                # <IN> <skip> <set>
                if ptr >= end or not _charset(
                    code, pattern + 1, code_point(string, ptr)
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += _word(code, pattern)
                ptr += 1

            elif op == MARK:
                # <MARK> <gid>
                i = _word(code, pattern)
                if i & 1:
                    state.lastindex = i // 2 + 1
                if i > state.lastmark:
                    # The marks between the last one and this one have not been reached.
                    j = state.lastmark + 1
                    while j < i:
                        array_set(state.marks, j, -1)
                        j += 1
                    state.lastmark = i
                array_set(state.marks, i, ptr)
                pattern += 1

            elif op == SUCCESS:
                if toplevel and (
                    (state.match_all and ptr != state.end)
                    or (state.must_advance and ptr == state.start)
                ):
                    ret = False
                    step = _EXIT
                    continue
                state.ptr = ptr
                ret = True
                step = _EXIT

            elif op == JUMP or op == INFO:
                # <JUMP> <offset>
                pattern += _word(code, pattern)

            elif op == BRANCH:
                # <BRANCH> <0=skip> code <JUMP> ... <NULL>
                lastmark = state.lastmark
                lastindex = state.lastindex
                if state.repeat != -1:
                    _mark_push(state, lastmark)
                step = _BRANCH_NEXT

            elif op == REPEAT_ONE:
                # <REPEAT_ONE> <skip> <1=min> <2=max> item <SUCCESS> tail
                least = _word(code, pattern + 1)
                if least > end - ptr:
                    ret = False
                    step = _EXIT
                    continue

                state.ptr = ptr
                count = _count(state, pattern + 3, _word(code, pattern + 2))
                ptr += count

                if count < least:
                    ret = False
                    step = _EXIT
                    continue

                tail = pattern + _word(code, pattern)
                next_op = _word(code, tail)
                if (
                    next_op == SUCCESS
                    and ptr == state.end
                    and not (toplevel and state.must_advance and ptr == state.start)
                ):
                    # tail is empty.  we're finished
                    state.ptr = ptr
                    ret = True
                    step = _EXIT
                    continue

                lastmark = state.lastmark
                lastindex = state.lastindex
                if state.repeat != -1:
                    _mark_push(state, lastmark)

                if next_op == LITERAL:
                    # tail starts with a literal. skip positions where
                    # the rest of the pattern cannot possibly match
                    u = _word(code, tail + 1)
                    step = _REPEAT_ONE_1_NEXT
                else:
                    step = _REPEAT_ONE_2_NEXT

            elif op == CATEGORY:
                # <CATEGORY> <code>
                if ptr >= end or not _category(
                    _word(code, pattern), code_point(string, ptr)
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == AT:
                # <AT> <code>
                if not _at(state, ptr, _word(code, pattern)):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1

            elif op == ANY:
                if ptr >= end or code_point(string, ptr) == 10:
                    ret = False
                    step = _EXIT
                    continue
                ptr += 1

            elif op == ANY_ALL:
                if ptr >= end:
                    ret = False
                    step = _EXIT
                    continue
                ptr += 1

            elif op == NOT_LITERAL:
                # <NOT_LITERAL> <code>
                if ptr >= end or code_point(string, ptr) == _word(code, pattern):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == LITERAL_IGNORE:
                if ptr >= end or ascii_tolower(code_point(string, ptr)) != _word(
                    code, pattern
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == LITERAL_UNI_IGNORE:
                if ptr >= end or unicode_tolower(code_point(string, ptr)) != _word(
                    code, pattern
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == NOT_LITERAL_IGNORE:
                if ptr >= end or ascii_tolower(code_point(string, ptr)) == _word(
                    code, pattern
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == NOT_LITERAL_UNI_IGNORE:
                if ptr >= end or unicode_tolower(code_point(string, ptr)) == _word(
                    code, pattern
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1
                ptr += 1

            elif op == IN_IGNORE:
                if ptr >= end or not _charset(
                    code, pattern + 1, ascii_tolower(code_point(string, ptr))
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += _word(code, pattern)
                ptr += 1

            elif op == IN_UNI_IGNORE:
                if ptr >= end or not _charset(
                    code, pattern + 1, unicode_tolower(code_point(string, ptr))
                ):
                    ret = False
                    step = _EXIT
                    continue
                pattern += _word(code, pattern)
                ptr += 1

            elif op == MIN_REPEAT_ONE:
                # <MIN_REPEAT_ONE> <skip> <1=min> <2=max> item <SUCCESS> tail
                least = _word(code, pattern + 1)
                if least > end - ptr:
                    ret = False
                    step = _EXIT
                    continue

                state.ptr = ptr

                if least == 0:
                    count = 0
                else:
                    # count using pattern min as the maximum
                    count = _count(state, pattern + 3, least)
                    if count < least:
                        ret = False
                        step = _EXIT
                        continue
                    ptr += count

                if _word(code, pattern + _word(code, pattern)) == SUCCESS and not (
                    toplevel
                    and (
                        (state.match_all and ptr != state.end)
                        or (state.must_advance and ptr == state.start)
                    )
                ):
                    # tail is empty.  we're finished
                    state.ptr = ptr
                    ret = True
                    step = _EXIT
                else:
                    lastmark = state.lastmark
                    lastindex = state.lastindex
                    if state.repeat != -1:
                        _mark_push(state, lastmark)
                    step = _MIN_REPEAT_ONE_NEXT

            elif op == POSSESSIVE_REPEAT_ONE:
                # <POSSESSIVE_REPEAT_ONE> <skip> <1=min> <2=max> item <SUCCESS> tail
                least = _word(code, pattern + 1)
                if ptr + least > end:
                    ret = False
                    step = _EXIT
                    continue

                state.ptr = ptr

                count = _count(state, pattern + 3, _word(code, pattern + 2))
                ptr += count

                if count < least:
                    ret = False
                    step = _EXIT
                    continue

                pattern += _word(code, pattern)

                if (
                    _word(code, pattern) == SUCCESS
                    and ptr == state.end
                    and not (toplevel and state.must_advance and ptr == state.start)
                ):
                    # tail is empty.  we're finished
                    state.ptr = ptr
                    ret = True
                    step = _EXIT

            elif op == REPEAT:
                # <REPEAT> <skip> <1=min> <2=max> <3=repeat_index> item <UNTIL> tail
                u = _repeat_new(state, pattern)
                state.repeat = u

                state.ptr = ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += _word(code, pattern)
                jump = _JUMP_REPEAT
                step = _ENTRANCE

            elif op == MAX_UNTIL:
                # <REPEAT> <skip> <1=min> <2=max> item <MAX_UNTIL> tail
                u = state.repeat
                if u == -1:
                    stop("an internal error in the engine of the regular expressions")

                state.ptr = ptr

                count = array_get(state.rep_count, u) + 1
                body = array_get(state.rep_pattern, u)

                if count < _word(code, body + 1):
                    # not enough matches
                    array_set(state.rep_count, u, count)
                    _save(
                        state,
                        pattern,
                        ptr,
                        count,
                        u,
                        lastmark,
                        lastindex,
                        toplevel,
                        jump,
                    )
                    pattern = body + 3
                    jump = _JUMP_UNTIL_1
                    step = _ENTRANCE
                    continue

                most = _word(code, body + 2)
                if (most == _UNBOUNDED or count < most) and state.ptr != array_get(
                    state.rep_last_ptr, u
                ):
                    # we may have enough matches, but if we can
                    # match another item, do so
                    array_set(state.rep_count, u, count)
                    lastmark = state.lastmark
                    lastindex = state.lastindex
                    _mark_push(state, lastmark)
                    # zero-width match protection
                    _data_push(state, array_get(state.rep_last_ptr, u))
                    array_set(state.rep_last_ptr, u, state.ptr)
                    _save(
                        state,
                        pattern,
                        ptr,
                        count,
                        u,
                        lastmark,
                        lastindex,
                        toplevel,
                        jump,
                    )
                    pattern = body + 3
                    jump = _JUMP_MAX_UNTIL_2
                    step = _ENTRANCE
                    continue

                step = _MAX_UNTIL_TAIL

            elif op == MIN_UNTIL:
                # <REPEAT> <skip> <1=min> <2=max> item <MIN_UNTIL> tail
                u = state.repeat
                if u == -1:
                    stop("an internal error in the engine of the regular expressions")

                state.ptr = ptr

                count = array_get(state.rep_count, u) + 1
                body = array_get(state.rep_pattern, u)

                if count < _word(code, body + 1):
                    # not enough matches
                    array_set(state.rep_count, u, count)
                    _save(
                        state,
                        pattern,
                        ptr,
                        count,
                        u,
                        lastmark,
                        lastindex,
                        toplevel,
                        jump,
                    )
                    pattern = body + 3
                    jump = _JUMP_UNTIL_1
                    step = _ENTRANCE
                    continue

                # see if the tail matches
                state.repeat = array_get(state.rep_prev, u)

                lastmark = state.lastmark
                lastindex = state.lastindex
                if state.repeat != -1:
                    _mark_push(state, lastmark)

                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                jump = _JUMP_MIN_UNTIL_2
                step = _ENTRANCE

            elif op == POSSESSIVE_REPEAT:
                # <POSSESSIVE_REPEAT> <skip> <1=min> <2=max> pattern <SUCCESS> tail
                state.ptr = ptr
                u = _repeat_new(state, -1)
                state.repeat = u
                count = 0
                step = _POSS_REPEAT_MIN

            elif op == ATOMIC_GROUP:
                # <ATOMIC_GROUP> <skip> pattern <SUCCESS> tail
                state.ptr = ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += 1
                toplevel = False
                jump = _JUMP_ATOMIC_GROUP
                step = _ENTRANCE

            elif op == GROUPREF or op == GROUPREF_IGNORE or op == GROUPREF_UNI_IGNORE:
                groupref = _word(code, pattern) * 2
                if groupref >= state.lastmark:
                    ret = False
                    step = _EXIT
                    continue
                p = array_get(state.marks, groupref)
                e = array_get(state.marks, groupref + 1)
                if p == -1 or e == -1 or e < p:
                    ret = False
                    step = _EXIT
                    continue
                ptr = _group_end(string, ptr, end, p, e, op)
                if ptr < 0:
                    ret = False
                    step = _EXIT
                    continue
                pattern += 1

            elif op == GROUPREF_EXISTS:
                # <GROUPREF_EXISTS> <group> <skip> codeyes <JUMP> codeno ...
                groupref = _word(code, pattern) * 2
                if groupref >= state.lastmark:
                    pattern += _word(code, pattern + 1)
                    continue
                p = array_get(state.marks, groupref)
                e = array_get(state.marks, groupref + 1)
                if p == -1 or e == -1 or e < p:
                    pattern += _word(code, pattern + 1)
                    continue
                pattern += 2

            elif op == ASSERT:
                # <ASSERT> <skip> <back> <pattern>
                back = u32_int(code, pattern + 1)
                if ptr < back:
                    ret = False
                    step = _EXIT
                    continue
                state.ptr = ptr - back
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += 2
                toplevel = False
                jump = _JUMP_ASSERT
                step = _ENTRANCE

            elif op == ASSERT_NOT:
                # <ASSERT_NOT> <skip> <back> <pattern>
                back = u32_int(code, pattern + 1)
                if ptr >= back:
                    state.ptr = ptr - back
                    lastmark = state.lastmark
                    lastindex = state.lastindex
                    if state.repeat != -1:
                        _mark_push(state, lastmark)
                    _save(
                        state,
                        pattern,
                        ptr,
                        count,
                        u,
                        lastmark,
                        lastindex,
                        toplevel,
                        jump,
                    )
                    pattern += 2
                    toplevel = False
                    jump = _JUMP_ASSERT_NOT
                    step = _ENTRANCE
                    continue
                pattern += _word(code, pattern)

            elif op == FAILURE:
                ret = False
                step = _EXIT

            else:
                stop_unsupported("an operation of the locale in a regular expression")

        elif step == _ENTRANCE:
            ptr = state.ptr
            step = _DISPATCH
            if _word(code, pattern) == INFO:
                # <INFO> <1=skip> <2=flags> <3=min> ...
                least = u32_int(code, pattern + 3)
                if least != 0 and 0 <= end - ptr < least:
                    ret = False
                    step = _EXIT
                    continue
                pattern += _word(code, pattern + 1) + 1

        elif step == _EXIT:
            if state.depth == base:
                return ret
            step = jump
            state.depth -= 1
            at = state.depth * _CONTEXT
            contexts = state.contexts
            pattern = array_get(contexts, at)
            ptr = array_get(contexts, at + 1)
            count = array_get(contexts, at + 2)
            u = array_get(contexts, at + 3)
            lastmark = array_get(contexts, at + 4)
            lastindex = array_get(contexts, at + 5)
            toplevel = array_get(contexts, at + 6) != 0
            jump = array_get(contexts, at + 7)

        elif step == _BRANCH_NEXT:
            found = False
            skip = _word(code, pattern)
            while skip != 0:
                head = _word(code, pattern + 1)
                if head == LITERAL and (
                    ptr >= end or code_point(string, ptr) != _word(code, pattern + 2)
                ):
                    pattern += skip
                    skip = _word(code, pattern)
                    continue
                if head == IN and (
                    ptr >= end
                    or not _charset(code, pattern + 3, code_point(string, ptr))
                ):
                    pattern += skip
                    skip = _word(code, pattern)
                    continue
                found = True
                break
            if found:
                state.ptr = ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += 1
                jump = _JUMP_BRANCH
                step = _ENTRANCE
            else:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT

        elif step == _JUMP_BRANCH:
            if ret:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                step = _EXIT
                continue
            if state.repeat != -1:
                _mark_pop_keep(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex
            pattern += _word(code, pattern)
            step = _BRANCH_NEXT

        elif step == _REPEAT_ONE_1_NEXT:
            least = _word(code, pattern + 1)
            while count >= least and (ptr >= end or code_point(string, ptr) != u):
                ptr -= 1
                count -= 1
            if count < least:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT
                continue
            state.ptr = ptr
            _save(state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump)
            pattern += _word(code, pattern)
            jump = _JUMP_REPEAT_ONE_1
            step = _ENTRANCE

        elif step == _JUMP_REPEAT_ONE_1 or step == _JUMP_REPEAT_ONE_2:
            if ret:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                step = _EXIT
                continue
            if state.repeat != -1:
                _mark_pop_keep(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex

            ptr -= 1
            count -= 1
            if step == _JUMP_REPEAT_ONE_1:
                step = _REPEAT_ONE_1_NEXT
            else:
                step = _REPEAT_ONE_2_NEXT

        elif step == _REPEAT_ONE_2_NEXT:
            if count >= _word(code, pattern + 1):
                state.ptr = ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += _word(code, pattern)
                jump = _JUMP_REPEAT_ONE_2
                step = _ENTRANCE
            else:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT

        elif step == _MIN_REPEAT_ONE_NEXT:
            most = _word(code, pattern + 2)
            if most == _UNBOUNDED or count <= most:
                state.ptr = ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += _word(code, pattern)
                jump = _JUMP_MIN_REPEAT_ONE
                step = _ENTRANCE
            else:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT

        elif step == _JUMP_MIN_REPEAT_ONE:
            if ret:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                step = _EXIT
                continue
            if state.repeat != -1:
                _mark_pop_keep(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex

            state.ptr = ptr
            if _count(state, pattern + 3, 1) == 0:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT
                continue
            ptr += 1
            count += 1
            step = _MIN_REPEAT_ONE_NEXT

        elif step == _JUMP_REPEAT:
            state.repeat = array_get(state.rep_prev, u)
            state.reps -= 1
            step = _EXIT

        elif step == _JUMP_UNTIL_1:
            if ret:
                step = _EXIT
                continue
            array_set(state.rep_count, u, count - 1)
            state.ptr = ptr
            step = _EXIT

        elif step == _JUMP_MAX_UNTIL_2:
            array_set(state.rep_last_ptr, u, _data_pop(state))
            if ret:
                _mark_pop_discard(state, lastmark)
                step = _EXIT
                continue
            _mark_pop(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex
            array_set(state.rep_count, u, count - 1)
            state.ptr = ptr
            step = _MAX_UNTIL_TAIL

        elif step == _MAX_UNTIL_TAIL:
            # cannot match more repeated items here.  make sure the
            # tail matches
            state.repeat = array_get(state.rep_prev, u)
            _save(state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump)
            jump = _JUMP_MAX_UNTIL_3
            step = _ENTRANCE

        elif step == _JUMP_MAX_UNTIL_3:
            state.repeat = u
            if not ret:
                state.ptr = ptr
            step = _EXIT

        elif step == _JUMP_MIN_UNTIL_2:
            repeat_of_tail = state.repeat
            state.repeat = u

            if ret:
                if repeat_of_tail != -1:
                    _mark_pop_discard(state, lastmark)
                step = _EXIT
                continue
            if repeat_of_tail != -1:
                _mark_pop(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex

            state.ptr = ptr

            body = array_get(state.rep_pattern, u)
            most = _word(code, body + 2)
            if (most != _UNBOUNDED and count >= most) or state.ptr == array_get(
                state.rep_last_ptr, u
            ):
                ret = False
                step = _EXIT
                continue

            array_set(state.rep_count, u, count)
            # zero-width match protection
            _data_push(state, array_get(state.rep_last_ptr, u))
            array_set(state.rep_last_ptr, u, state.ptr)
            _save(state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump)
            pattern = body + 3
            jump = _JUMP_MIN_UNTIL_3
            step = _ENTRANCE

        elif step == _JUMP_MIN_UNTIL_3:
            array_set(state.rep_last_ptr, u, _data_pop(state))
            if ret:
                step = _EXIT
                continue
            array_set(state.rep_count, u, count - 1)
            state.ptr = ptr
            step = _EXIT

        elif step == _POSS_REPEAT_MIN:
            # Check for minimum required matches.
            if count < _word(code, pattern + 1):
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += 3
                toplevel = False
                jump = _JUMP_POSS_REPEAT_1
                step = _ENTRANCE
            else:
                ptr = -1
                step = _POSS_REPEAT_MORE

        elif step == _JUMP_POSS_REPEAT_1:
            if ret:
                count += 1
                step = _POSS_REPEAT_MIN
                continue
            state.ptr = ptr
            state.repeat = array_get(state.rep_prev, u)
            state.reps -= 1
            step = _EXIT

        elif step == _POSS_REPEAT_MORE:
            most = _word(code, pattern + 2)
            if (most == _UNBOUNDED or count < most) and state.ptr != ptr:
                lastmark = state.lastmark
                lastindex = state.lastindex
                _mark_push(state, lastmark)
                ptr = state.ptr
                _save(
                    state, pattern, ptr, count, u, lastmark, lastindex, toplevel, jump
                )
                pattern += 3
                toplevel = False
                jump = _JUMP_POSS_REPEAT_2
                step = _ENTRANCE
            else:
                step = _POSS_REPEAT_DONE

        elif step == _JUMP_POSS_REPEAT_2:
            if ret:
                _mark_pop_discard(state, lastmark)
                count += 1
                step = _POSS_REPEAT_MORE
                continue
            _mark_pop(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex
            state.ptr = ptr
            step = _POSS_REPEAT_DONE

        elif step == _POSS_REPEAT_DONE:
            state.repeat = array_get(state.rep_prev, u)
            state.reps -= 1
            pattern += _word(code, pattern) + 1
            ptr = state.ptr
            step = _DISPATCH

        elif step == _JUMP_ATOMIC_GROUP:
            if not ret:
                state.ptr = ptr
                step = _EXIT
                continue
            pattern += _word(code, pattern)
            ptr = state.ptr
            step = _DISPATCH

        elif step == _JUMP_ASSERT:
            if not ret:
                step = _EXIT
                continue
            pattern += _word(code, pattern)
            step = _DISPATCH

        elif step == _JUMP_ASSERT_NOT:
            if ret:
                if state.repeat != -1:
                    _mark_pop_discard(state, lastmark)
                ret = False
                step = _EXIT
                continue
            if state.repeat != -1:
                _mark_pop(state, lastmark)
            state.lastmark = lastmark
            state.lastindex = lastindex
            pattern += _word(code, pattern)
            step = _DISPATCH

        else:
            stop("an internal error in the engine of the regular expressions")
