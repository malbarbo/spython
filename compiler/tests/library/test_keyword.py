# Lib/test/test_keyword.py of CPython 3.13.5, with the licence in compiler/library/Lib/LICENSE.txt.
# Changes: the types of the parameters, a call for each test at the end,
# and four tests are out. Two run `exec`, which a compiled program does not have, and two
# assign a list to `keyword.kwlist` and `keyword.softkwlist`.
import keyword
import unittest


class Test_iskeyword(unittest.TestCase):
    def test_true_is_a_keyword(self) -> None:
        self.assertTrue(keyword.iskeyword('True'))

    def test_uppercase_true_is_not_a_keyword(self) -> None:
        self.assertFalse(keyword.iskeyword('TRUE'))

    def test_none_value_is_not_a_keyword(self) -> None:
        self.assertFalse(keyword.iskeyword(None))

    def test_async_and_await_are_keywords(self) -> None:
        self.assertIn("async", keyword.kwlist)
        self.assertIn("await", keyword.kwlist)

    def test_soft_keywords(self) -> None:
        self.assertIn("type", keyword.softkwlist)
        self.assertIn("match", keyword.softkwlist)
        self.assertIn("case", keyword.softkwlist)
        self.assertIn("_", keyword.softkwlist)

    def test_keywords_are_sorted(self) -> None:
        self.assertListEqual(sorted(keyword.kwlist), keyword.kwlist)

    def test_softkeywords_are_sorted(self) -> None:
        self.assertListEqual(sorted(keyword.softkwlist), keyword.softkwlist)


if __name__ == '__main__':
    t0 = Test_iskeyword()
    t0.run('Test_iskeyword.test_true_is_a_keyword', t0.test_true_is_a_keyword)
    t1 = Test_iskeyword()
    t1.run('Test_iskeyword.test_uppercase_true_is_not_a_keyword', t1.test_uppercase_true_is_not_a_keyword)
    t2 = Test_iskeyword()
    t2.run('Test_iskeyword.test_none_value_is_not_a_keyword', t2.test_none_value_is_not_a_keyword)
    t3 = Test_iskeyword()
    t3.run('Test_iskeyword.test_async_and_await_are_keywords', t3.test_async_and_await_are_keywords)
    t4 = Test_iskeyword()
    t4.run('Test_iskeyword.test_soft_keywords', t4.test_soft_keywords)
    t5 = Test_iskeyword()
    t5.run('Test_iskeyword.test_keywords_are_sorted', t5.test_keywords_are_sorted)
    t6 = Test_iskeyword()
    t6.run('Test_iskeyword.test_softkeywords_are_sorted', t6.test_softkeywords_are_sorted)
