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


def plural(n: int) -> str:
    """The ending of a word that counts `n` things."""
    return "" if n == 1 else "s"
