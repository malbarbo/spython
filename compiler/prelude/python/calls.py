"""The messages of the `TypeError` that CPython raises when the arguments of a call do not fit
the parameters of the function. `func` is the name of the function as CPython gives it, as `f`,
`C.m` or `C.__init__`, and each count of arguments counts `self` as CPython does."""


def multiple_values(func: str, name: str) -> str:
    """The message of an argument by name for the parameter `name`, which an argument by place
    already takes."""
    return func + "() got multiple values for argument '" + name + "'"


def unexpected_keyword(func: str, name: str) -> str:
    """The message of an argument by name without a parameter of its name."""
    return func + "() got an unexpected keyword argument '" + name + "'"


def positional_only_as_keyword(func: str, names: list[str]) -> str:
    """The message of the arguments by name for the positional-only parameters `names`, in the
    order of the parameters."""
    return (
        func
        + "() got some positional-only arguments passed as keyword arguments: '"
        + ", ".join(names)
        + "'"
    )


def too_many_positional(
    func: str, least: int, most: int, given: int, keyword_only: int
) -> str:
    """The message of `given` arguments by place for a function that takes from `least` to
    `most` of them, with `keyword_only` arguments by name for keyword-only parameters."""
    if least == most:
        takes = str(most) + " positional argument" + plural(most)
    else:
        takes = "from " + str(least) + " to " + str(most) + " positional arguments"
    if keyword_only == 0:
        verb = " was given" if given == 1 else " were given"
        return func + "() takes " + takes + " but " + str(given) + verb
    return (
        func
        + "() takes "
        + takes
        + " but "
        + str(given)
        + " positional argument"
        + plural(given)
        + " (and "
        + str(keyword_only)
        + " keyword-only argument"
        + plural(keyword_only)
        + ") were given"
    )


def missing_arguments(func: str, keyword_only: bool, names: list[str]) -> str:
    """The message of the required parameters `names`, positional or keyword-only, that no
    argument takes. `names` is not empty."""
    n = len(names)
    quoted = ["'" + name + "'" for name in names]
    if n == 1:
        listed = quoted[0]
    elif n == 2:
        listed = quoted[0] + " and " + quoted[1]
    else:
        listed = ", ".join(quoted[: n - 1]) + ", and " + quoted[n - 1]
    kind = "keyword-only" if keyword_only else "positional"
    return (
        func
        + "() missing "
        + str(n)
        + " required "
        + kind
        + " argument"
        + plural(n)
        + ": "
        + listed
    )


def takes_no_arguments(func: str) -> str:
    """The message of a call with arguments of a class without an `__init__`."""
    return func + "() takes no arguments"


def no_arguments(func: str, args: list[object], kw: dict[str, object]) -> None:
    """Raises the `TypeError` of CPython for a call of `func`, a class without an `__init__`,
    when `args` or `kw` has an argument."""
    if len(args) > 0 or len(kw) > 0:
        raise TypeError(takes_no_arguments(func))


def plural(n: int) -> str:
    """The ending of a word that counts `n` things."""
    return "" if n == 1 else "s"


def add_keyword(func: str, kw: dict[str, object], name: str, value: object) -> None:
    """Puts the argument `value` by name `name` in `kw`, the arguments by name of a call of the
    function `func`, named with its module. CPython raises when a `**` gave the name already."""
    if name in kw:
        raise TypeError(
            func + "() got multiple values for keyword argument '" + name + "'"
        )
    kw[name] = value


def add_keywords(func: str, kw: dict[str, object], d: dict[str, object]) -> None:
    """Puts each item of `d`, the value of a `**` in a call of `func`, in `kw`, in the order of
    `d`."""
    for name, value in d.items():
        add_keyword(func, kw, name, value)


class Params:
    """The parameters of the function `func`, for a call that binds its arguments when it runs.
    `names` has the parameters by place, then the keyword-only ones, and `required` says which
    of them have no default. The first `positional_only` of them take an argument by place alone,
    and the first `positional` take an argument by place. `rest` is `True` when the function has
    `*args`, and `keywords` when it has `**kwargs`."""

    func: str
    names: list[str]
    required: list[bool]
    positional_only: int
    positional: int
    rest: bool
    keywords: bool

    def __init__(
        self,
        func: str,
        names: list[str],
        required: list[bool],
        positional_only: int,
        positional: int,
        rest: bool,
        keywords: bool,
    ) -> None:
        self.func = func
        self.names = names
        self.required = required
        self.positional_only = positional_only
        self.positional = positional
        self.rest = rest
        self.keywords = keywords


def bind(
    p: Params, args: list[object], kw: dict[str, object], defaults: list[object]
) -> list[object]:
    """The value of each parameter of `p` for the arguments `args` by place and `kw` by name, as
    CPython binds them. The values follow `names`, with the tuple of `*args` and the `dict` of
    `**kwargs` after them, and a parameter without an argument takes its item of `defaults`.
    The errors follow the order of CPython. The names come first, in the order of `kw`, then the
    count of the arguments by place, then the missing ones."""
    given = len(args)
    taken = min(given, p.positional)
    count = len(p.names)
    extra: dict[str, object] = {}
    by_name = 0
    for name, value in kw.items():
        i = find_name(p, name)
        if i < 0:
            if p.keywords:
                extra[name] = value
                continue
            only = [param for param in p.names[: p.positional_only] if param in kw]
            if len(only) > 0:
                raise TypeError(positional_only_as_keyword(p.func, only))
            raise TypeError(unexpected_keyword(p.func, name))
        if i < taken:
            raise TypeError(multiple_values(p.func, name))
        if i >= p.positional:
            by_name += 1
    if given > p.positional and not p.rest:
        least = p.positional
        for i in range(p.positional):
            if not p.required[i]:
                least -= 1
        raise TypeError(
            too_many_positional(p.func, least, p.positional, given, by_name)
        )
    missing = [
        p.names[i]
        for i in range(taken, p.positional)
        if p.required[i] and not by_name_in(p, kw, i)
    ]
    if len(missing) > 0:
        raise TypeError(missing_arguments(p.func, False, missing))
    missing = [
        p.names[i]
        for i in range(p.positional, count)
        if p.required[i] and not by_name_in(p, kw, i)
    ]
    if len(missing) > 0:
        raise TypeError(missing_arguments(p.func, True, missing))
    values: list[object] = []
    for i in range(count):
        if i < taken:
            values.append(args[i])
        elif by_name_in(p, kw, i):
            values.append(kw[p.names[i]])
        else:
            values.append(defaults[i])
    if p.rest:
        values.append(tuple(args[taken:]))
    if p.keywords:
        values.append(extra)
    return values


def bind_method(
    p: Params,
    receiver: object,
    args: list[object],
    kw: dict[str, object],
    defaults: list[object],
) -> list[object]:
    """[`bind`] for a method, whose first parameter takes `receiver` as CPython puts it before
    the arguments by place of a bound method."""
    return bind(p, [receiver] + args, kw, defaults)


def find_name(p: Params, name: str) -> int:
    """The place in `names` of the parameter `name` that takes an argument by name, and -1 when
    no such parameter has the name."""
    for i in range(p.positional_only, len(p.names)):
        if p.names[i] == name:
            return i
    return -1


def by_name_in(p: Params, kw: dict[str, object], i: int) -> bool:
    """Returns `True` if `kw` has an argument by name for the parameter `i` of `p`, `False`
    otherwise. A positional-only parameter takes no argument by name."""
    return i >= p.positional_only and p.names[i] in kw
