def f(v: object) -> None:
    if isinstance(v, dict):
        n = v["xs"]
        if isinstance(n, list):
            print(len(n))


f({"xs": [1, 2]})
