class C:
    def __init__(self) -> None:
        self.ch = 46

    def next(self) -> None:
        self.ch = 47

    def f(self) -> None:
        if self.ch == 46:
            self.next()
            if self.ch == 47:
                print(self.ch + 1)


C().f()
