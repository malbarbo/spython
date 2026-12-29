"""The part of `unittest` that the tests of CPython in this directory use.

The `unittest` of CPython finds the tests by their names at run time, which a compiled program
cannot do, so each test file ends with a call for each of its tests."""

import re
from typing import Callable, Sequence


class Raises:
    """The context that `assertRaises` and `assertRaisesRegex` give."""

    def __init__(self, expected: type[Exception], regex: str) -> None:
        self.expected = expected
        self.regex = regex

    def __enter__(self) -> None:
        pass

    def __exit__(
        self,
        kind: object,
        error: object,
        traceback: object,
    ) -> bool:
        if error is None:
            raise AssertionError(f"{self.expected.__name__} not raised")
        if not isinstance(error, self.expected):
            return False
        if re.search(self.regex, str(error)) is None:
            raise AssertionError(f'"{self.regex}" does not match "{error}"')
        return True


class SubTest:
    """The context that `subTest` gives. A failure ends the program, so it says nothing more."""

    def __enter__(self) -> None:
        pass

    def __exit__(self, kind: object, error: object, traceback: object) -> None:
        pass


class TestCase:
    def setUp(self) -> None:
        pass

    def run(self, name: str, test: Callable[[], None]) -> None:
        """Runs `test`, a method of the object, after `setUp`. A failure ends the program."""
        self.setUp()
        test()
        print(name, "ok")

    def assertEqual(self, first: object, second: object, msg: str = "") -> None:
        if not first == second:
            raise AssertionError(f"{first!r} != {second!r} {msg}")

    def assertListEqual(self, first: list[str], second: list[str]) -> None:
        self.assertEqual(first, second)

    def assertAlmostEqual(self, first: float, second: float) -> None:
        if first != second and round(abs(first - second), 7) != 0:
            raise AssertionError(f"{first!r} != {second!r} within 7 places")

    def assertTrue(self, value: object, msg: str = "") -> None:
        if not value:
            raise AssertionError(f"{value!r} is not true {msg}")

    def assertFalse(self, value: object) -> None:
        if value:
            raise AssertionError(f"{value!r} is not false")

    def assertNotEqual(self, first: object, second: object, msg: str = "") -> None:
        if not first != second:
            raise AssertionError(f"{first!r} == {second!r} {msg}")

    def assertLess(self, first: float, second: float) -> None:
        if not first < second:
            raise AssertionError(f"{first!r} not less than {second!r}")

    def assertLessEqual(self, first: float, second: float) -> None:
        if not first <= second:
            raise AssertionError(f"{first!r} not less than or equal to {second!r}")

    def assertIn(self, member: object, container: Sequence[object]) -> None:
        if member not in container:
            raise AssertionError(f"{member!r} not found in {container!r}")

    def assertNotIn(self, member: object, container: Sequence[object]) -> None:
        if member in container:
            raise AssertionError(f"{member!r} found in {container!r}")

    def assertGreater(self, first: float, second: float) -> None:
        if not first > second:
            raise AssertionError(f"{first!r} not greater than {second!r}")

    def fail(self, msg: str) -> None:
        raise AssertionError(msg)

    def subTest(self, **params: object) -> SubTest:
        return SubTest()

    def assertRaises(self, expected: type[Exception]) -> Raises:
        return Raises(expected, "")

    def assertRaisesRegex(self, expected: type[Exception], regex: str) -> Raises:
        return Raises(expected, regex)
