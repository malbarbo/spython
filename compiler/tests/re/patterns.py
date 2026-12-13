"""Random patterns of regular expressions, for the tests that compare the regular expressions of
the prelude with those of CPython. `pattern` builds a pattern from the parts of the syntax, which
CPython mostly accepts, and `soup` joins the special characters at random, which CPython mostly
refuses."""

import random

_LITERALS = [
    "a",
    "b",
    "c",
    "x",
    "A",
    "B",
    "Z",
    "0",
    "1",
    "9",
    "_",
    "-",
    " ",
    ",",
    ":",
    "\n",
    "é",
    "É",
    "ß",
    "ſ",
    "K",
    "k",
    "K",
    "ı",
    "İ",
    "i",
    "I",
    "s",
    "S",
    "σ",
    "Σ",
    "ς",
    "ͅ",
    "ι",
    "µ",
    "μ",
    "ǅ",
    "ﬅ",
    "ﬆ",
    "в",
    "ᲀ",
    "\U00010400",
    "\U00010428",
    "\U0001f600",
    "一",
    "￿",
]

_ESCAPES = [
    r"\d",
    r"\D",
    r"\w",
    r"\W",
    r"\s",
    r"\S",
    r"\x41",
    r"\x7a",
    r"\xe9",
    r"é",
    r"Σ",
    r"\U0001F600",
    r"\U00010400",
    r"\0",
    r"\012",
    r"\177",
    r"\n",
    r"\t",
    r"\\",
    r"\.",
    r"\*",
    r"\[",
    r"\-",
    r"\(",
    r"\a",
    r"\f",
    r"\v",
]

_ANCHORS = ["^", "$", r"\A", r"\Z", r"\b", r"\B"]

_SET_ITEMS = [
    "a",
    "b",
    "z",
    "A",
    "Z",
    "0",
    "9",
    "_",
    "é",
    "ſ",
    "K",
    "σ",
    "ς",
    "ͅ",
    "µ",
    "ǅ",
    "\U00010400",
    "\U0001f600",
    "一",
    "￿",
    r"\d",
    r"\w",
    r"\s",
    r"\W",
    r"\S",
    r"\D",
    "a-z",
    "A-Z",
    "0-9",
    "a-c",
    "x-x",
    "Ā-˿",
    "Ͱ-Ͽ",
    "一-鿿",
    "\U00010000-\U0001ffff",
    "\U00010400-\U0001044f",
    "\x00-\x7f",
    "\x80-\xff",
    " -~",
    r"\x41-\x5a",
    r"Ā-ſ",
    r"\]",
    r"\-",
    r"\\",
    "^",
    ".",
    "*",
    "(",
    "|",
]

_QUANTIFIERS = [
    "*",
    "+",
    "?",
    "{2}",
    "{0}",
    "{1,}",
    "{,3}",
    "{2,4}",
    "{0,1}",
    "{3,3}",
    "{1000}",
    "{,}",
    "{100000}",
    "{0,65535}",
    "{65536}",
    "{2,1}",
]

_FLAGS = ["i", "m", "s", "x", "a", "u"]

_SOUP = [
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "?",
    "*",
    "+",
    "|",
    "\\",
    "P",
    "<",
    ">",
    "=",
    "!",
    "#",
    "-",
    ":",
    "a",
    "b",
    "1",
    "0",
    "9",
    ",",
    "^",
    "$",
    "i",
    "x",
    "L",
    "u",
    "a",
    "g",
    "N",
    "U",
    "\n",
    " ",
    ".",
    "&",
    "~",
    "_",
    "é",
]

FLAGS = [0, 2, 8, 16, 64, 256, 2 | 256, 2 | 8 | 16, 32, 2 | 32, 4, 32 | 256, 2 | 64]


def flags(rng):
    return rng.choice(FLAGS)


def pattern(rng, depth=0):
    """A pattern of up to four parts, with groups of up to four levels."""
    state = {"groups": 0, "names": 0}
    text = _alternation(rng, depth, state)
    if rng.random() < 0.1:
        text = "(?" + "".join(rng.sample(_FLAGS[:4], rng.randint(1, 2))) + ")" + text
    return text


def _alternation(rng, depth, state):
    branches = [
        _sequence(rng, depth, state) for _ in range(rng.choice([1, 1, 1, 2, 3]))
    ]
    return "|".join(branches)


def _sequence(rng, depth, state):
    return "".join(_piece(rng, depth, state) for _ in range(rng.randint(0, 4)))


def _piece(rng, depth, state):
    atom = _atom(rng, depth, state)
    r = rng.random()
    if r < 0.35:
        quantifier = rng.choice(_QUANTIFIERS)
        suffix = rng.choice(["", "", "?", "+"])
        return atom + quantifier + suffix
    return atom


def _atom(rng, depth, state):
    r = rng.random()
    if depth >= 4 or r < 0.3:
        return rng.choice(_LITERALS)
    if r < 0.4:
        return rng.choice(_ESCAPES)
    if r < 0.45:
        return rng.choice(_ANCHORS)
    if r < 0.5:
        return "."
    if r < 0.62:
        return _set(rng)
    if r < 0.67 and state["groups"]:
        group = rng.randint(1, state["groups"] + 1)
        if rng.random() < 0.5 or not state["names"]:
            return "\\%d" % group
        return "(?P=n%d)" % rng.randint(1, state["names"])
    if r < 0.7 and state["groups"]:
        group = rng.randint(1, state["groups"] + 1)
        yes = _sequence(rng, depth + 1, state)
        if rng.random() < 0.5:
            return "(?(%d)%s)" % (group, yes)
        return "(?(%d)%s|%s)" % (group, yes, _sequence(rng, depth + 1, state))
    inner = _alternation(rng, depth + 1, state)
    r = rng.random()
    if r < 0.3:
        state["groups"] += 1
        return "(" + inner + ")"
    if r < 0.4:
        state["groups"] += 1
        state["names"] += 1
        return "(?P<n%d>%s)" % (state["names"], inner)
    if r < 0.5:
        return "(?:" + inner + ")"
    if r < 0.58:
        return "(?>" + inner + ")"
    if r < 0.66:
        return rng.choice(["(?=", "(?!"]) + inner + ")"
    if r < 0.78:
        fixed = "".join(
            rng.choice(_LITERALS + _ESCAPES[:6]) for _ in range(rng.randint(0, 3))
        )
        if rng.random() < 0.3:
            fixed = inner
        return rng.choice(["(?<=", "(?<!"]) + fixed + ")"
    on = "".join(rng.sample(["i", "m", "s", "x"], rng.randint(0, 2)))
    off = "".join(
        f for f in rng.sample(["i", "m", "s", "x"], rng.randint(0, 2)) if f not in on
    )
    if rng.random() < 0.2:
        on += rng.choice(["a", "u", "L"])
    if not on and not off:
        on = "i"
    return "(?" + on + ("-" + off if off else "") + ":" + inner + ")"


def _set(rng):
    negate = "^" if rng.random() < 0.3 else ""
    items = "".join(rng.choice(_SET_ITEMS) for _ in range(rng.randint(1, 5)))
    return "[" + negate + items + "]"


def soup(rng):
    """A short string of the characters that the syntax gives a meaning."""
    return "".join(rng.choice(_SOUP) for _ in range(rng.randint(1, 12)))


def generate(seed, count, with_soup=True):
    """`count` pairs of a pattern and its flags, half of them from `pattern` and half from
    `soup`, or all from `pattern` without `with_soup`."""
    rng = random.Random(seed)
    for i in range(count):
        text = pattern(rng) if i % 2 == 0 or not with_soup else soup(rng)
        yield text, flags(rng)
