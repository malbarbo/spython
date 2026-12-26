def f(s: str) -> int:
    '''
    >>> f("""a
    ... b""", 1 + 'a')
    3
    '''
    return len(s)
