"""The class of `set`, whose copy for the type of the items is the class of a `set` of the
program.

The class follows `setobject.c` of CPython 3.13. Each slot of the table holds an item and its
`hash`, or is empty, or is the slot of a removed item. A search looks at the 9 slots after a
slot before it jumps, as CPython does, so the items come out in the order of CPython."""

from __spython_prelude__.intrinsics import (
    I64,
    Array,
    array_get,
    array_len,
    array_new,
    array_set,
    during_repr,
    exact,
    hash_of,
    i64,
    i64_int,
    i64_shr_u,
    in_repr,
    same,
    unset,
)
from __spython_prelude__.iterators import Iter


def probe_start(h: I64, mask: int) -> int:
    """The first slot of a search for `h` in a table of `mask + 1` slots."""
    return i64_int(h & i64(mask))


def probe_next(i: int, perturb: I64, mask: int) -> int:
    """The slot after `i` in a search. The caller shifts `perturb` by 5 bits before each call."""
    return (i * 5 + 1 + i64_int(perturb & i64(mask))) & mask


def search_hash(key: object) -> I64:
    """The `hash` with which a `set` looks for `key`. A `set` has no `hash`, and CPython looks for
    the `frozenset` of its items."""
    if isinstance(key, Set):
        return key.items_hash()
    return hash_of(key)


class Set[T]:
    # The item of each slot. Only a slot in use holds one.
    keys: Array[T]
    hashes: Array[I64]
    # 0 for an empty slot, 1 for a slot in use and 2 for the slot of a removed item.
    states: Array[int]
    # How many slots are not empty.
    fill: int
    used: int
    mask: int

    def __init__(self) -> None:
        keys: Array[T] = array_new(0)
        hashes: Array[I64] = array_new(0)
        states: Array[int] = array_new(0)
        self.keys = keys
        self.hashes = hashes
        self.states = states
        self.fill = 0
        self.used = 0
        self.mask = 0
        self.new_table(8)

    def __len__(self) -> int:
        return self.used

    def __contains__(self, key: T) -> bool:
        return self.find(key, search_hash(key)) >= 0

    def contains_object(self, key: object) -> bool:
        """`key in self`, for a `key` outside the type of the items, which an `Iterable` gives."""
        return self.find(key, search_hash(key)) >= 0

    def add(self, key: T) -> None:
        self.add_entry(key, hash_of(key))

    def remove(self, key: T) -> None:
        if not self.discard_entry(key, search_hash(key)):
            raise KeyError(key)

    def discard(self, key: T) -> None:
        self.discard_entry(key, search_hash(key))

    def clear(self) -> None:
        self.new_table(8)
        self.fill = 0
        self.used = 0

    def done(self, items: Array[T]) -> Set[T]:
        """Puts `items`, the items of a literal, in the `set`, in order, and gives the `set`, as
        `BUILD_SET` does."""
        for i in range(array_len(items)):
            self.add(array_get(items, i))
        return self

    def frozen(self) -> Set[T]:
        """A new `set` with the items of the `set`, put in one by one in the order of its slots.
        CPython makes a `frozenset` of a display of constants, and the merge of the constants of
        the code makes the `frozenset` again in this way."""
        new: Set[T] = Set()
        for i in range(self.mask + 1):
            if array_get(self.states, i) == 1:
                new.add_entry(array_get(self.keys, i), array_get(self.hashes, i))
        return new

    def from_iter(self, it: Iter[T]) -> Set[T]:
        """Puts the items that `it` gives in the `set`, in order, and gives the `set`, as
        `set_update_iterable` does."""
        found, x = it.next()
        while found:
            self.add(x)
            found, x = it.next()
        return self

    def new_table(self, size: int) -> None:
        """Gives the `set` an empty table of `size` slots, and keeps `fill` and `used`."""
        keys: Array[T] = array_new(size)
        hashes: Array[I64] = array_new(size)
        states: Array[int] = array_new(size)
        self.keys = keys
        self.hashes = hashes
        self.states = states
        self.mask = size - 1

    def put(self, i: int, key: T, h: I64) -> None:
        array_set(self.keys, i, key)
        array_set(self.hashes, i, h)
        array_set(self.states, i, 1)

    def changed(self, keys: Array[T], i: int, key: T) -> bool:
        """Returns `True` if the comparison with `key`, the item of slot `i` of the table `keys`,
        changed the table or the slot, `False` otherwise. An item without a reference has no
        `__eq__` that changes the `set`."""
        if not same(self.keys, keys) or array_get(self.states, i) != 1:
            return True
        return same(key, key) and not same(array_get(keys, i), key)

    def find[U](self, key: U, h: I64) -> int:
        """The slot of `key`, whose `hash` is `h`, or -1 when the `set` has no such item. The item
        of the slot is on the left of `==`. A comparison that changes the table or the slot starts
        the search again, as `set_lookkey` does."""
        keys = self.keys
        states = self.states
        mask = self.mask
        i = probe_start(h, mask)
        perturb = h
        while True:
            j = i
            last = i + 9 if i + 9 <= mask else i
            while j <= last:
                state = array_get(states, j)
                if state == 0:
                    return -1
                if state == 1 and array_get(self.hashes, j) == h:
                    k = array_get(keys, j)
                    if same(k, key):
                        return j
                    equal = k == key
                    if self.changed(keys, j, k):
                        return self.find(key, h)
                    if equal:
                        return j
                j += 1
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)

    def add_entry(self, key: T, h: I64) -> None:
        """Puts `key`, whose `hash` is `h`, in the `set`, as `set_add_entry` does. The item goes
        to the last slot of a removed item that the search passes, or else to the empty slot
        that ends the search. A `set` that keeps an item equal to `key` keeps its own."""
        keys = self.keys
        states = self.states
        mask = self.mask
        i = probe_start(h, mask)
        free = -1
        perturb = h
        while True:
            j = i
            last = i + 9 if i + 9 <= mask else i
            while j <= last:
                state = array_get(states, j)
                if state == 0:
                    if free < 0:
                        self.fill += 1
                        self.used += 1
                        self.put(j, key, h)
                        if self.fill * 5 >= mask * 3:
                            self.resize(
                                self.used * 2 if self.used > 50000 else self.used * 4
                            )
                        return
                    if array_get(states, free) != 2:
                        self.add_entry(key, h)
                        return
                    self.used += 1
                    self.put(free, key, h)
                    return
                if state == 1:
                    if array_get(self.hashes, j) == h:
                        k = array_get(keys, j)
                        if same(k, key):
                            return
                        equal = k == key
                        if equal:
                            return
                        if self.changed(keys, j, k):
                            self.add_entry(key, h)
                            return
                else:
                    free = j
                j += 1
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)

    def insert_clean(self, key: T, h: I64) -> None:
        """Puts `key`, whose `hash` is `h`, in the first empty slot of its search, in a table
        without removed items or an item equal to `key`."""
        states = self.states
        mask = self.mask
        i = probe_start(h, mask)
        perturb = h
        while True:
            j = i
            last = i + 9 if i + 9 <= mask else i
            while j <= last:
                if array_get(states, j) == 0:
                    self.put(j, key, h)
                    return
                j += 1
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)

    def resize(self, minused: int) -> None:
        """Moves the items to a new table, whose size is the first power of 2 from 8 above
        `minused`, as `set_table_resize` does. A table of 8 slots without removed items stays."""
        size = 8
        while size <= minused:
            size *= 2
        if size == 8 and self.mask == 7 and self.fill == self.used:
            return
        keys = self.keys
        hashes = self.hashes
        states = self.states
        n = self.mask + 1
        self.new_table(size)
        self.fill = self.used
        for i in range(n):
            if array_get(states, i) == 1:
                self.insert_clean(array_get(keys, i), array_get(hashes, i))

    def discard_entry(self, key: T, h: I64) -> bool:
        """Removes `key`, whose `hash` is `h`. Returns `True` if the `set` had `key`, `False`
        otherwise."""
        i = self.find(key, h)
        if i < 0:
            return False
        array_set(self.states, i, 2)
        self.used -= 1
        return True

    def presize(self, n: int) -> None:
        """Makes room for `n` more items, as `set_merge` and `set_update_dict` do."""
        if (self.fill + n) * 5 >= self.mask * 3:
            self.resize((self.used + n) * 2)

    def merge(self, other: Set[T]) -> None:
        """Puts the items of `other` in the `set`, as `set_merge` does. An empty `set` takes the
        slots of `other` as they are when the two tables have the same size, and puts the items
        in the order of the slots of `other` otherwise."""
        if same(self, other) or other.used == 0:
            return
        self.presize(other.used)
        if self.fill == 0 and self.mask == other.mask and other.fill == other.used:
            for i in range(other.mask + 1):
                if array_get(other.states, i) == 1:
                    self.put(i, array_get(other.keys, i), array_get(other.hashes, i))
            self.fill = other.fill
            self.used = other.used
            return
        if self.fill == 0:
            self.fill = other.used
            self.used = other.used
            for i in range(other.mask + 1):
                if array_get(other.states, i) == 1:
                    self.insert_clean(
                        array_get(other.keys, i), array_get(other.hashes, i)
                    )
            return
        i = 0
        while i <= other.mask:
            if array_get(other.states, i) == 1:
                self.add_entry(array_get(other.keys, i), array_get(other.hashes, i))
            i += 1

    def copy(self) -> Set[T]:
        new: Set[T] = Set()
        new.merge(self)
        return new

    def iter(self) -> SetIter[T]:
        return SetIter(self)

    def __repr__(self) -> str:
        """The `repr` of the `set`, which is also its `str`. A `set` inside its own `repr` is
        `set(...)`, as in CPython."""
        if in_repr(self):
            return "set(...)"
        if self.used == 0:
            return "set()"
        return during_repr(self, self.items_repr())

    def items_repr(self) -> str:
        """The `repr` of a `set` with items. The `repr` of each item comes after the list of
        the items, as in `set_repr`."""
        items: list[T] = []
        for i in range(self.mask + 1):
            if array_get(self.states, i) == 1:
                items.append(array_get(self.keys, i))
        parts: list[str] = []
        for x in items:
            parts.append(repr(x))
        return "{" + ", ".join(parts) + "}"

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a `set` with the same items, `False` otherwise. A `set` of
        another type gives its items as values of any type."""
        o = exact(self, other)
        if o is not None:
            return self.used == o.used and self.issubset(o)
        # A `frozenset` is equal to a `set` with the same items.
        if isinstance(other, FrozenSet):
            return self.__eq__(other.set_object())
        if not isinstance(other, Set):
            return False
        if self.used != other.__len__():
            return False
        i = 0
        while i <= self.mask:
            if array_get(self.states, i) == 1 and (
                other.find_object(array_get(self.keys, i), array_get(self.hashes, i))
                < 0
            ):
                return False
            i += 1
        return True

    def find_object(self, key: object, h: I64) -> int:
        """`find` of an item of any type, for the `==` of a `set` of another type."""
        return self.find(key, h)

    def items_hash(self) -> I64:
        """The `hash` of the `frozenset` of the items, the xor of the shuffled bits of the `hash`
        of each item, as `frozenset_hash` of CPython 3.13 gives it. CPython keeps -1 for an
        error, and takes it to 590923713."""
        h = i64(0)
        i = 0
        while i <= self.mask:
            if array_get(self.states, i) == 1:
                item = array_get(self.hashes, i)
                h ^= (item ^ i64(89869747) ^ item << i64(16)) * i64(3644798167)
            i += 1
        h ^= (i64(self.used) + i64(1)) * i64(1927868237)
        h ^= i64_shr_u(h, i64(11)) ^ i64_shr_u(h, i64(25))
        h = h * i64(69069) + i64(907133923)
        if h == i64(-1):
            h = i64(590923713)
        return h

    def next_slot(self, i: int) -> int:
        """The first slot from `i` on that holds an item, or -1 past the last one, for a loop over
        a `set` of any type."""
        while i <= self.mask:
            if array_get(self.states, i) == 1:
                return i
            i += 1
        return -1

    def slot_object(self, i: int) -> object:
        """The item of the slot `i`, which holds one."""
        return array_get(self.keys, i)

    def __le__(self, other: Set[T]) -> bool:
        return self.issubset(other)

    def __lt__(self, other: Set[T]) -> bool:
        if self.used >= other.used:
            return False
        return self.issubset(other)

    def __ge__(self, other: Set[T]) -> bool:
        return other.issubset(self)

    def __gt__(self, other: Set[T]) -> bool:
        if self.used <= other.used:
            return False
        return other.issubset(self)

    def issubset(self, other: Set[T]) -> bool:
        """Returns `True` if `other` has each item of the `set`, `False` otherwise. The item of
        `other` is on the left of `==`."""
        if self.used > other.used:
            return False
        i = 0
        while i <= self.mask:
            if (
                array_get(self.states, i) == 1
                and other.find(array_get(self.keys, i), array_get(self.hashes, i)) < 0
            ):
                return False
            i += 1
        return True

    def issubset_iter(self, it: Iter[T]) -> bool:
        """Returns `True` if `it` gives each item of the `set`, `False` otherwise, as
        `set_issubset` tells it for an iterable that is not a `set`, by the size of the
        intersection."""
        return self.intersection_iter(it).used == self.used

    def issuperset_iter(self, it: Iter[T]) -> bool:
        """Returns `True` if the `set` has each item that `it` gives, `False` otherwise. The loop
        stops at the first item that the `set` does not have."""
        found, key = it.next()
        while found:
            if self.find(key, hash_of(key)) < 0:
                return False
            found, key = it.next()
        return True

    def isdisjoint(self, other: Set[T]) -> bool:
        """Returns `True` if the two `set`s have no item in common, `False` otherwise. The search
        goes over the smaller `set` and looks for each item in the other one."""
        if same(self, other):
            return self.used == 0
        big = self
        small = other
        if other.used > self.used:
            big = other
            small = self
        i = small.next_slot(0)
        while i >= 0:
            if big.find(array_get(small.keys, i), array_get(small.hashes, i)) >= 0:
                return False
            i = small.next_slot(i + 1)
        return True

    def isdisjoint_iter(self, it: Iter[T]) -> bool:
        """Returns `True` if the `set` has no item that `it` gives, `False` otherwise. The loop
        stops at the first item that the `set` has."""
        found, key = it.next()
        while found:
            if self.find(key, hash_of(key)) >= 0:
                return False
            found, key = it.next()
        return True

    def __or__(self, other: Set[T]) -> Set[T]:
        result = self.copy()
        if not same(self, other):
            result.merge(other)
        return result

    def __ior__(self, other: Set[T]) -> Set[T]:
        self.merge(other)
        return self

    def __and__(self, other: Set[T]) -> Set[T]:
        """The items of both `set`s, as `set_intersection` gives them. The search goes over the
        smaller `set` and looks for each item in the other one."""
        if same(self, other):
            return self.copy()
        result: Set[T] = Set()
        big = self
        small = other
        if other.used > self.used:
            big = other
            small = self
        i = 0
        while i <= small.mask:
            if array_get(small.states, i) == 1:
                key = array_get(small.keys, i)
                h = array_get(small.hashes, i)
                if big.find(key, h) >= 0:
                    result.add_entry(key, h)
            i += 1
        return result

    def __iand__(self, other: Set[T]) -> Set[T]:
        """Keeps the items that `other` has. The `set` takes the table of the intersection, as
        `set_intersection_update` does."""
        self.become(self & other)
        return self

    def become(self, other: Set[T]) -> None:
        """Takes the table of `other`, as `set_swap_bodies` does."""
        self.keys = other.keys
        self.hashes = other.hashes
        self.states = other.states
        self.fill = other.fill
        self.used = other.used
        self.mask = other.mask

    def intersection_iter(self, it: Iter[T]) -> Set[T]:
        """The items that `it` gives and the `set` has, as `set_intersection` gives them for an
        iterable that is not a `set`. The loop stops once the result has as many items as the
        `set`."""
        result: Set[T] = Set()
        found, key = it.next()
        while found:
            h = hash_of(key)
            if self.find(key, h) >= 0:
                result.add_entry(key, h)
                if result.used >= self.used:
                    return result
            found, key = it.next()
        return result

    def __sub__(self, other: Set[T]) -> Set[T]:
        """The items of the `set` that `other` does not have, as `set_difference` gives them. A
        copy of a `set` with more than 4 times the items of `other` loses the items of `other`."""
        if self.used // 4 > other.used:
            result = self.copy()
            result.remove_all(other)
            return result
        rest: Set[T] = Set()
        i = 0
        while i <= self.mask:
            if array_get(self.states, i) == 1:
                key = array_get(self.keys, i)
                h = array_get(self.hashes, i)
                if other.find(key, h) < 0:
                    rest.add_entry(key, h)
            i += 1
        return rest

    def __isub__(self, other: Set[T]) -> Set[T]:
        self.remove_all(other)
        return self

    def remove_all(self, other: Set[T]) -> None:
        """Removes the items of `other`, as `set_difference_update_internal` does. When `other`
        has more than 8 times the items of the `set`, the items to remove are the ones of both."""
        if same(self, other):
            self.clear()
            return
        if other.used // 8 > self.used:
            other = self & other
        i = 0
        while i <= other.mask:
            if array_get(other.states, i) == 1:
                self.discard_entry(array_get(other.keys, i), array_get(other.hashes, i))
            i += 1
        self.shrink()

    def shrink(self) -> None:
        """Moves the items to a new table when more than a quarter of the slots hold removed
        items."""
        if self.fill - self.used > self.mask // 4:
            self.resize(self.used * 2 if self.used > 50000 else self.used * 4)

    def remove_iter(self, it: Iter[T]) -> None:
        """Removes the items that `it` gives, as `set_difference_update_internal` does for an
        iterable that is not a `set`."""
        found, key = it.next()
        while found:
            self.discard_entry(key, hash_of(key))
            found, key = it.next()
        self.shrink()

    def difference_iter(self, it: Iter[T]) -> Set[T]:
        """The items of the `set` that `it` does not give, as `set_copy_and_difference` gives
        them."""
        result = self.copy()
        result.remove_iter(it)
        return result

    def __xor__(self, other: Set[T]) -> Set[T]:
        """The items of one `set` alone, as `set_symmetric_difference` gives them. The result
        takes the items of `other`, and then each item of the `set` goes in or out of it."""
        result: Set[T] = Set()
        result.merge(other)
        result.toggle_all(self)
        return result

    def __ixor__(self, other: Set[T]) -> Set[T]:
        if same(self, other):
            self.clear()
        else:
            self.toggle_all(other)
        return self

    def toggle_all(self, other: Set[T]) -> None:
        """Removes each item of `other` that the `set` has, and puts in the others, as
        `set_symmetric_difference_update_set` does."""
        i = 0
        while i <= other.mask:
            if array_get(other.states, i) == 1:
                key = array_get(other.keys, i)
                h = array_get(other.hashes, i)
                if not self.discard_entry(key, h):
                    self.add_entry(key, h)
            i += 1

    def toggle_iter(self, it: Iter[T]) -> None:
        """Removes each item of `it` that the `set` has, and puts in the others, as
        `set_symmetric_difference_update` does for an iterable that is not a `set`, which first
        becomes a `set`."""
        other: Set[T] = Set()
        self.toggle_all(other.from_iter(it))


class SetIter[T](Iter[T]):
    """A `for` over a `set`, which follows `setiter_iternext` of CPython 3.13."""

    s: Set[T]
    # The first slot that the loop has yet to see.
    pos: int
    # The size of the `set` when the loop started, -1 after a change of the size, and -2 after
    # the end, past which the loop sees no change of the `set`.
    used: int

    def __init__(self, s: Set[T]) -> None:
        self.s = s
        self.pos = 0
        self.used = s.used

    def type_name(self) -> str:
        return "set_iterator"

    def next(self) -> tuple[bool, T]:
        """Returns `True` and the next item of the `set`, or `False` past the last one. A change
        of the size of the `set` raises `RuntimeError`."""
        s = self.s
        if self.used != s.used:
            if self.used == -2:
                return False, unset()
            # CPython raises again at each later call, even after the size comes back.
            self.used = -1
            raise RuntimeError("Set changed size during iteration")
        i = self.pos
        mask = s.mask
        while i <= mask and array_get(s.states, i) != 1:
            i += 1
        self.pos = i + 1
        if i > mask:
            self.used = -2
            return False, unset()
        return True, array_get(s.keys, i)


class FrozenSet[T]:
    """The class of `frozenset`, a `set` that no method changes, which holds its items in a
    `set` that nothing else holds."""

    s: Set[T]
    h: I64
    hashed: bool

    def __init__(self, s: Set[T]) -> None:
        self.s = s
        self.h = i64(0)
        self.hashed = False

    def __len__(self) -> int:
        return self.s.used

    def body(self) -> Set[T]:
        return self.s

    def __contains__(self, key: T) -> bool:
        return key in self.s

    def contains_object(self, key: object) -> bool:
        """`key in self`, for a `key` outside the type of the items, which an `Iterable` gives."""
        return self.s.contains_object(key)

    def __repr__(self) -> str:
        """The `repr` of the `frozenset`, which is also its `str`, as `set_repr` gives it."""
        if in_repr(self):
            return "frozenset(...)"
        if self.s.used == 0:
            return "frozenset()"
        return during_repr(self, "frozenset(" + self.s.items_repr() + ")")

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a `set` or a `frozenset` with the same items, `False`
        otherwise. Two `frozenset`s with kept hashes that differ are not equal, as in
        `set_richcompare`, which then compares no item."""
        o = exact(self, other)
        if o is not None:
            if self.hashed and o.hashed and self.h != o.h:
                return False
            return self.s.__eq__(o.s)
        if isinstance(other, FrozenSet):
            return self.s.__eq__(other.set_object())
        return self.s.__eq__(other)

    def set_object(self) -> object:
        """The `set` of the items, for the `==` of a `frozenset` of another type."""
        return self.s

    def hash(self) -> I64:
        """The `hash` of the `frozenset`. The first call keeps it, since the items never
        change."""
        if self.hashed:
            return self.h
        h = self.s.items_hash()
        self.h = h
        self.hashed = True
        return self.h

    def __le__(self, other: FrozenSet[T]) -> bool:
        return self.s.issubset(other.s)

    def __lt__(self, other: FrozenSet[T]) -> bool:
        return self.s < other.s

    def __ge__(self, other: FrozenSet[T]) -> bool:
        return other.s.issubset(self.s)

    def __gt__(self, other: FrozenSet[T]) -> bool:
        return self.s > other.s

    def __or__(self, other: FrozenSet[T]) -> FrozenSet[T]:
        return FrozenSet(self.s | other.s)

    def __and__(self, other: FrozenSet[T]) -> FrozenSet[T]:
        return FrozenSet(self.s & other.s)

    def __sub__(self, other: FrozenSet[T]) -> FrozenSet[T]:
        return FrozenSet(self.s - other.s)

    def __xor__(self, other: FrozenSet[T]) -> FrozenSet[T]:
        return FrozenSet(self.s ^ other.s)

    def copy(self) -> FrozenSet[T]:
        return self

    def iter(self) -> SetIter[T]:
        return SetIter(self.s)
