class A:
    def __eq__(self, other: object) -> bool:
        return isinstance(other, A)

    def __hash__(self) -> int:
        return hash((1, 2))


print(len({A(): 1}))
