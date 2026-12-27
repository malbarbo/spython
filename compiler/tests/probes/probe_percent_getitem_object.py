class D:
    def __getitem__(self, k: object) -> str:
        return "v"


print("%(a)s" % D())
