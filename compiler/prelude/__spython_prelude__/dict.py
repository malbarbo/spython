"""The class of `dict`, whose copy for the types of the keys and of the values is the class of a
`dict` of the program.

The class follows the compact `dict` of CPython 3.13. Each entry has a `hash`, a key and a value,
in the order of insertion. A table of indices gives the index of the entry of each slot plus 1, 0
for an empty slot and -1 for the slot of a removed entry, so that a new table starts empty. A
removed entry keeps its place until the table grows, so
the growth of the table happens where it happens in CPython. The arrays of the entries have room
for the entries that the table takes, two thirds of its slots, as in CPython."""

from __spython_prelude__.arrays import copied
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
    i64_shr_u,
    in_repr,
    member_repr,
    same,
    stop_unsupported,
    type_name,
    unset,
)
from __spython_prelude__.iterators import Iter
from __spython_prelude__.list import items_of
from __spython_prelude__.set import FrozenSet, Set, probe_next, probe_start


def unhashable(x: object) -> I64:
    """The `hash` of `x`, an object of a class without one, which raises as in CPython."""
    raise TypeError("unhashable type: '" + type_name(x) + "'")


def is_exact_str(key: object) -> bool:
    """Returns `True` if `key` is a `str` and no member of a `StrEnum`, `False` otherwise, as
    `PyUnicode_CheckExact` tells the keys of a table of `str` alone."""
    return isinstance(key, str) and member_repr(key) is None


class Dict[K, V]:
    # The slots of the table. An empty array stands for the table of an empty `dict` of CPython,
    # which takes no entry.
    indices: Array[int]
    hashes: Array[I64]
    key_array: Array[K]
    value_array: Array[V]
    # Whether each entry is in the `dict`.
    live: Array[bool]
    # How many entries the arrays hold, with the removed ones.
    entries: int
    used: int
    # How many entries the table takes before it grows.
    usable: int
    # Whether the table is one that CPython keeps for keys of `str` alone. A key of another type
    # makes CPython move the entries to a new table.
    unicode: bool

    def __init__(self) -> None:
        indices: Array[int] = array_new(0)
        hashes: Array[I64] = array_new(0)
        keys: Array[K] = array_new(0)
        values: Array[V] = array_new(0)
        live: Array[bool] = array_new(0)
        self.indices = indices
        self.hashes = hashes
        self.key_array = keys
        self.value_array = values
        self.live = live
        self.entries = 0
        self.used = 0
        self.usable = 0
        self.unicode = True

    def __len__(self) -> int:
        return self.used

    def __getitem__(self, key: K) -> V:
        ix = self.find(key, hash_of(key))
        if ix < 0:
            raise KeyError(key)
        return array_get(self.value_array, ix)

    def __setitem__(self, key: K, value: V) -> None:
        self.insert(key, hash_of(key), value)

    def __delitem__(self, key: K) -> None:
        # Unlike `pop`, `del` takes the `hash` of the key of an empty `dict` too.
        if self.remove_hashed(key, hash_of(key)) < 0:
            raise KeyError(key)

    def __eq__(self, other: object) -> bool:
        """Returns `True` if `other` is a `dict` with the same keys, each with an equal value,
        `False` otherwise. Each value of this `dict` is on the left of `==`, as in `dict_equal`."""
        o = exact(self, other)
        if o is not None:
            if self.used != o.used:
                return False
            i = self.next_entry(0)
            while i >= 0:
                value = array_get(self.value_array, i)
                ix = o.find(array_get(self.key_array, i), array_get(self.hashes, i))
                if ix < 0:
                    return False
                found = array_get(o.value_array, ix)
                if not (same(value, found) or value == found):
                    return False
                i = self.next_entry(i + 1)
            return True
        # A `dict` of other types gives its keys and values as values of any type.
        if not isinstance(other, Dict):
            return False
        if self.used != other.__len__():
            return False
        i = self.next_entry(0)
        while i >= 0:
            value = array_get(self.value_array, i)
            ix = other.find_object(
                array_get(self.key_array, i), array_get(self.hashes, i)
            )
            if ix < 0:
                return False
            theirs = other.value_object(ix)
            if not (same(value, theirs) or value == theirs):
                return False
            i = self.next_entry(i + 1)
        return True

    def find_object(self, key: object, h: I64) -> int:
        """`find` of a key of any type, for the `==` of a `dict` of other types."""
        return self.find(key, h)

    def value_object(self, ix: int) -> object:
        """The value of the entry at `ix`, for the `==` of a `dict` of other types."""
        return array_get(self.value_array, ix)

    def __contains__(self, key: K) -> bool:
        return self.find(key, hash_of(key)) >= 0

    def contains_object(self, key: object) -> bool:
        """Returns `True` if the `dict` has `key`, a key of any type, `False` otherwise. A `Mapping`
        calls it with a key outside the type of the keys of the `dict`."""
        return self.find(key, hash_of(key)) >= 0

    def keys(self) -> DictKeys[K, V]:
        return DictKeys(self)

    def values(self) -> DictValues[K, V]:
        return DictValues(self)

    def items(self) -> DictItems[K, V]:
        return DictItems(self)

    def get(self, key: K) -> V | None:
        ix = self.find(key, hash_of(key))
        if ix < 0:
            return None
        return array_get(self.value_array, ix)

    def get_or[D](self, key: K, default: D) -> V | D:
        ix = self.find(key, hash_of(key))
        if ix < 0:
            return default
        return array_get(self.value_array, ix)

    def get_or_none(self, key: K) -> V | None:
        return self.get(key)

    def setdefault(self, key: K, default: V) -> V:
        h = hash_of(key)
        self.admit(key)
        ix = self.find(key, h)
        if ix >= 0:
            return array_get(self.value_array, ix)
        self.insert_new(key, h, default)
        return default

    def pop(self, key: K) -> V:
        ix = self.remove(key)
        if ix < 0:
            raise KeyError(key)
        return array_get(self.value_array, ix)

    def pop_or[D](self, key: K, default: D) -> V | D:
        ix = self.remove(key)
        if ix < 0:
            return default
        return array_get(self.value_array, ix)

    def pop_or_none(self, key: K) -> V | None:
        ix = self.remove(key)
        if ix < 0:
            return None
        return array_get(self.value_array, ix)

    def popitem(self) -> tuple[K, V]:
        """Removes the last entry and gives its key and its value. The slot of the entry stays
        taken, so the table takes no more entries than before, as in CPython."""
        if self.used == 0:
            raise KeyError("popitem(): dictionary is empty")
        i = self.entries - 1
        while not array_get(self.live, i):
            i -= 1
        array_set(self.indices, self.slot_of(array_get(self.hashes, i), i), -1)
        array_set(self.live, i, False)
        self.entries = i
        self.used -= 1
        return (array_get(self.key_array, i), array_get(self.value_array, i))

    def copy(self) -> Dict[K, V]:
        """A new `dict` with the items of this one. A table with few removed entries goes to
        the copy as it is, and the copy of another one has a new table, as in CPython."""
        new: Dict[K, V] = Dict()
        if self.used == 0:
            return new
        if self.used >= self.entries * 2 // 3:
            new.clone(self)
        else:
            new.merge(self)
        return new

    def clone(self, other: Dict[K, V]) -> None:
        """Gives the `dict` a copy of the table and of the entries of `other`, as
        `clone_combined_dict_keys` does."""
        self.indices = copied(other.indices)
        self.hashes = copied(other.hashes)
        self.key_array = copied(other.key_array)
        self.value_array = copied(other.value_array)
        self.live = copied(other.live)
        self.entries = other.entries
        self.used = other.used
        self.usable = other.usable
        self.unicode = other.unicode

    def merge(self, other: Dict[K, V]) -> None:
        """Puts the items of `other` in the `dict`, as `dict_dict_merge` does. An empty `dict`
        takes a copy of the table of `other` when `other` has no removed entry and a table that
        is the smallest one or more than a third full. Otherwise the table grows once, before
        the first item, when it has too little room for the items of `other`."""
        if same(self, other) or other.used == 0:
            return
        size = array_len(other.indices)
        if (
            self.used == 0
            and other.used == other.entries
            and (size == 8 or size // 2 * 2 // 3 < other.used)
        ):
            self.clone(other)
            return
        # An empty table stands for the table of 8 slots that CPython gives an empty `dict`.
        if max(array_len(self.indices), 8) * 2 // 3 < other.used:
            self.resize(((self.used + other.used) * 3 + 1) // 2, other.unicode)
        # A removal keeps the entries, so the loop goes on after it and skips the removed entry.
        entries = other.entries
        i = 0
        while i < entries:
            if array_get(other.live, i):
                self.insert(
                    array_get(other.key_array, i),
                    array_get(other.hashes, i),
                    array_get(other.value_array, i),
                )
                if entries != other.entries:
                    raise RuntimeError("dict mutated during update")
            i += 1

    def from_dict(self, other: Dict[K, V]) -> Dict[K, V]:
        """Puts the items of `other` in the `dict`, as `merge` does, and gives the `dict`."""
        self.merge(other)
        return self

    def from_pairs(self, it: Iter[tuple[K, V]]) -> Dict[K, V]:
        """Puts each key and value that `it` gives in the `dict`, in order, and gives the `dict`,
        as `PyDict_MergeFromSeq2` does."""
        found, pair = it.next()
        while found:
            key, value = pair
            self[key] = value
            found, pair = it.next()
        return self

    def from_keys(self, it: Iter[K], value: V) -> Dict[K, V]:
        """Puts each key that `it` gives in the `dict` with `value`, in order, and gives the `dict`,
        as `_PyDict_FromKeys` does for an iterable that is not a `dict` or a `set`."""
        found, key = it.next()
        while found:
            self[key] = value
            found, key = it.next()
        return self

    def put_items(self, keys: Array[K], values: Array[V]) -> Dict[K, V]:
        """Puts each key of `keys` with the value at the same index of `values` in the `dict`, one
        after the other, and gives the `dict`, as the keyword arguments of `dict` do."""
        for i in range(array_len(keys)):
            self[array_get(keys, i)] = array_get(values, i)
        return self

    def update_items(self, keys: Array[K], values: Array[V]) -> None:
        """Puts each key of `keys` with the value at the same index of `values` in the `dict`, as
        `dict.update` does with its keyword arguments. The table grows once, before the first
        item, when it has too little room for them, as in `merge`."""
        n = array_len(keys)
        if max(array_len(self.indices), 8) * 2 // 3 < n:
            self.resize(((self.used + n) * 3 + 1) // 2, True)
        self.put_items(keys, values)

    def __repr__(self) -> str:
        """The `repr` of the `dict`, which is also its `str`. A `dict` inside its own `repr` is
        `{...}`, as in CPython."""
        if in_repr(self):
            return "{...}"
        if self.used == 0:
            return "{}"
        return during_repr(self, self.items_repr())

    def items_repr(self) -> str:
        """The `repr` of a `dict` with items. The loop reads the entries again after each
        `repr`, which may change the `dict`, as `dict_repr` does."""
        parts: list[str] = []
        i = self.next_entry(0)
        while i >= 0:
            key = array_get(self.key_array, i)
            value = array_get(self.value_array, i)
            parts.append(repr(key) + ": " + repr(value))
            i = self.next_entry(i + 1)
        return "{" + ", ".join(parts) + "}"

    def clear(self) -> None:
        self.new_table(0, True)

    def iter(self) -> DictKeyIter[K, V]:
        return DictKeyIter(self)

    def reversed(self) -> DictRevKeyIter[K, V]:
        return DictRevKeyIter(self)

    def done(self, keys: Array[K], values: Array[V]) -> Dict[K, V]:
        """Puts in the `dict` the items of a literal, each key of `keys` with the value at the same
        index of `values`, in a table that CPython sizes for them, and gives the `dict`, as
        `BUILD_MAP` does."""
        n = array_len(keys)
        if n > 5:
            unicode = True
            for i in range(n):
                if not is_exact_str(array_get(keys, i)):
                    unicode = False
                    break
            self.resize(min((n * 3 + 1) // 2, 131072), unicode)
        for i in range(n):
            key = array_get(keys, i)
            self.insert(key, hash_of(key), array_get(values, i))
        return self

    def next_entry(self, i: int) -> int:
        """The first entry from `i` on that is in the `dict`, or -1 past the last one, for a loop
        over the entries that reads them again at each step, as `_PyDict_Next` does."""
        while i < self.entries:
            if array_get(self.live, i):
                return i
            i += 1
        return -1

    def find[U](self, key: U, h: I64) -> int:
        """The index of the entry of `key`, whose `hash` is `h`, or -1 when the `dict` has no such
        key. The key of the entry is on the left of `==`. A comparison that changes the table or
        removes the entry starts the search again, as in CPython."""
        indices = self.indices
        size = array_len(indices)
        if size == 0:
            return -1
        mask = size - 1
        i = probe_start(h, mask)
        perturb = h
        while True:
            ix = array_get(indices, i) - 1
            if ix >= 0:
                k = array_get(self.key_array, ix)
                if same(k, key):
                    return ix
                if array_get(self.hashes, ix) == h:
                    equal = k == key
                    if not same(self.indices, indices) or not array_get(self.live, ix):
                        return self.find(key, h)
                    if equal:
                        return ix
            elif ix == -1:
                return -1
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)

    def remove(self, key: K) -> int:
        """Removes the entry of `key` and gives its index, or -1 when the `dict` has no such key.
        The value of the entry stays in its place. An empty `dict` takes no `hash` of the key, as
        in `dict.pop` of CPython."""
        if self.used == 0:
            return -1
        return self.remove_hashed(key, hash_of(key))

    def remove_hashed(self, key: K, h: I64) -> int:
        """Removes the entry of `key`, whose `hash` is `h`, and gives its index, or -1 when the
        `dict` has no such key."""
        ix = self.find(key, h)
        if ix >= 0:
            array_set(self.indices, self.slot_of(h, ix), -1)
            array_set(self.live, ix, False)
            self.used -= 1
        return ix

    def slot_of(self, h: I64, ix: int) -> int:
        """The slot of the entry at `ix`, whose `hash` is `h`."""
        indices = self.indices
        mask = array_len(indices) - 1
        i = probe_start(h, mask)
        perturb = h
        while array_get(indices, i) != ix + 1:
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)
        return i

    def empty_slot(self, h: I64) -> int:
        """The first slot for `h` that holds no entry."""
        indices = self.indices
        mask = array_len(indices) - 1
        i = probe_start(h, mask)
        perturb = h
        while array_get(indices, i) > 0:
            perturb = i64_shr_u(perturb, i64(5))
            i = probe_next(i, perturb, mask)
        return i

    def insert(self, key: K, h: I64, value: V) -> None:
        """Puts `value` under `key`, whose `hash` is `h`. A key that the `dict` has keeps its first
        object."""
        self.admit(key)
        ix = self.find(key, h)
        if ix >= 0:
            array_set(self.value_array, ix, value)
            return
        self.insert_new(key, h, value)

    def admit(self, key: K) -> None:
        """Moves the entries of a table of `str` alone to a new one when `key`, which goes in the
        `dict`, is no exact `str`. CPython does it before it looks for the key."""
        if self.unicode and not is_exact_str(key) and array_len(self.indices) > 0:
            self.resize(self.used * 3, False)

    def insert_new(self, key: K, h: I64, value: V) -> None:
        """Puts `value` under `key`, whose `hash` is `h` and which the `dict` does not have, after
        `admit`."""
        if array_len(self.indices) == 0:
            self.new_table(8, is_exact_str(key))
        elif self.usable <= 0:
            self.resize(self.used * 3, True)
        n = self.entries
        array_set(self.indices, self.empty_slot(h), n + 1)
        array_set(self.hashes, n, h)
        array_set(self.key_array, n, key)
        array_set(self.value_array, n, value)
        array_set(self.live, n, True)
        self.entries = n + 1
        self.usable -= 1
        self.used += 1

    def new_table(self, size: int, unicode: bool) -> None:
        """Gives the `dict` an empty table of `size` slots, without entries, and arrays with room
        for the entries that the table takes."""
        indices: Array[int] = array_new(size)
        room = size * 2 // 3
        hashes: Array[I64] = array_new(room)
        keys: Array[K] = array_new(room)
        values: Array[V] = array_new(room)
        live: Array[bool] = array_new(room)
        self.indices = indices
        self.hashes = hashes
        self.key_array = keys
        self.value_array = values
        self.live = live
        self.entries = 0
        self.used = 0
        self.usable = room
        self.unicode = unicode

    def resize(self, minsize: int, unicode: bool) -> None:
        """Moves the entries in the `dict` to a new table, whose size is the first power of 2 from
        8 that is not below `minsize`, as `dictresize` does."""
        size = 8
        while size < minsize:
            size *= 2
        old_hashes = self.hashes
        old_keys = self.key_array
        old_values = self.value_array
        old_live = self.live
        n = self.entries
        used = self.used
        self.new_table(size, unicode and self.unicode)
        indices = self.indices
        hashes = self.hashes
        keys = self.key_array
        values = self.value_array
        live = self.live
        j = 0
        for i in range(n):
            if array_get(old_live, i):
                h = array_get(old_hashes, i)
                array_set(indices, self.empty_slot(h), j + 1)
                array_set(hashes, j, h)
                array_set(keys, j, array_get(old_keys, i))
                array_set(values, j, array_get(old_values, i))
                array_set(live, j, True)
                j += 1
        self.entries = j
        self.used = used
        self.usable -= j


class DictIterBase[K, V, T](Iter[T]):
    """The place of a loop over a `dict`, which follows `dictiter_iternextkey` of CPython 3.13.
    Each class that extends it gives the key, the value or both of the entry that `step`
    finds."""

    d: Dict[K, V]
    # The first entry that the loop has yet to see.
    pos: int
    # The size of the `dict` when the loop started, -1 after a change of the size, and -2 after
    # the end, past which the loop sees no change of the `dict`.
    used: int
    # How many entries the loop has yet to see.
    left: int

    def __init__(self, d: Dict[K, V]) -> None:
        self.d = d
        self.pos = 0
        self.used = d.used
        self.left = d.used

    def step(self) -> int:
        """The index of the next entry of the `dict`, or -1 past the last one. A change of the
        size of the `dict`, or one more entry than the loop expects, raises `RuntimeError`."""
        d = self.d
        if self.used != d.used:
            if self.used == -2:
                return -1
            # CPython raises again at each later call, even after the size comes back.
            self.used = -1
            raise RuntimeError("dictionary changed size during iteration")
        i = self.pos
        n = d.entries
        # The loop of `next_entry`, whose call makes a `for` over a `dict` about 40% slower in V8.
        while i < n and not array_get(d.live, i):
            i += 1
        if i >= n:
            self.used = -2
            return -1
        if self.left == 0:
            self.used = -2
            raise RuntimeError("dictionary keys changed during iteration")
        self.pos = i + 1
        self.left -= 1
        return i


class DictKeyIter[K, V](DictIterBase[K, V, K]):
    def type_name(self) -> str:
        return "dict_keyiterator"

    def next(self) -> tuple[bool, K]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, array_get(self.d.key_array, i)


class DictValueIter[K, V](DictIterBase[K, V, V]):
    def type_name(self) -> str:
        return "dict_valueiterator"

    def next(self) -> tuple[bool, V]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, array_get(self.d.value_array, i)


class DictItemIter[K, V](DictIterBase[K, V, tuple[K, V]]):
    def type_name(self) -> str:
        return "dict_itemiterator"

    def next(self) -> tuple[bool, tuple[K, V]]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, (array_get(self.d.key_array, i), array_get(self.d.value_array, i))


class DictRevIterBase[K, V, T](Iter[T]):
    """The place of a loop of `reversed` over a `dict`, which follows `dictreviter_iternext` of
    CPython 3.13. Each class that extends it gives the key, the value or both of the entry that
    `step` finds."""

    d: Dict[K, V]
    # The last entry that the loop has yet to see.
    pos: int
    # The size of the `dict` when the loop started, -1 after a change of the size, and -2 after
    # the end, past which the loop sees no change of the `dict`.
    used: int

    def __init__(self, d: Dict[K, V]) -> None:
        self.d = d
        self.pos = d.entries - 1
        self.used = d.used

    def step(self) -> int:
        """The index of the entry of the `dict` before the last one that the loop saw, or -1
        before the first one. A change of the size of the `dict`, or a resize that leaves an array
        of entries shorter than `pos`, raises `RuntimeError`."""
        d = self.d
        if self.used != d.used:
            if self.used == -2:
                return -1
            # CPython raises again at each later call, even after the size comes back.
            self.used = -1
            raise RuntimeError("dictionary changed size during iteration")
        i = self.pos
        # A resize that keeps the size may leave an array of entries shorter than `pos`, where
        # CPython 3.13 reads past its end. An entry after the last one of the dict,
        # inside the array, is empty.
        if i >= array_len(d.live):
            raise RuntimeError("dictionary keys changed during iteration")
        while i >= 0 and not array_get(d.live, i):
            i -= 1
        if i < 0:
            self.used = -2
            return -1
        self.pos = i - 1
        return i


class DictRevKeyIter[K, V](DictRevIterBase[K, V, K]):
    def type_name(self) -> str:
        return "dict_reversekeyiterator"

    def next(self) -> tuple[bool, K]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, array_get(self.d.key_array, i)


class DictRevValueIter[K, V](DictRevIterBase[K, V, V]):
    def type_name(self) -> str:
        return "dict_reversevalueiterator"

    def next(self) -> tuple[bool, V]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, array_get(self.d.value_array, i)


class DictRevItemIter[K, V](DictRevIterBase[K, V, tuple[K, V]]):
    def type_name(self) -> str:
        return "dict_reverseitemiterator"

    def next(self) -> tuple[bool, tuple[K, V]]:
        i = self.step()
        if i < 0:
            return False, unset()
        return True, (array_get(self.d.key_array, i), array_get(self.d.value_array, i))


class DictView[K, V]:
    """The base of the views of a `dict`, which see each change of the `dict`."""

    d: Dict[K, V]

    def __init__(self, d: Dict[K, V]) -> None:
        self.d = d

    def __len__(self) -> int:
        return self.d.used

    def source(self) -> Dict[K, V]:
        return self.d


class DictSetView[K, V, T](DictView[K, V]):
    """The base of the views of the keys and of the pairs of a `dict`, which compare as a `set`, as
    `dictview_richcompare` has it. `T` is the type of an item of the view."""

    def __contains__(self, x: T) -> bool:
        raise NotImplementedError

    def issuperset_iter(self, it: Iter[T]) -> bool:
        """Returns `True` if the view has each item that `it` gives, `False` otherwise, as
        `all_contained_in` finds it."""
        found, x = it.next()
        while found:
            if x not in self:
                return False
            found, x = it.next()
        return True

    def isdisjoint_iter(self, it: Iter[T]) -> bool:
        """Returns `True` if the view has no item that `it` gives, `False` otherwise. The loop
        stops at the first item that the view has."""
        found, x = it.next()
        while found:
            if x in self:
                return False
            found, x = it.next()
        return True

    def intersect(self, it: Iter[T]) -> Set[T]:
        """The items of `it` that the view has, as `_PyDictView_Intersect` gives them. Each one
        goes to `hash` again when it goes in the result."""
        result: Set[T] = Set()
        found, x = it.next()
        while found:
            if x in self:
                result.add(x)
            found, x = it.next()
        return result

    def within(self, other: object) -> bool:
        """Returns `True` if `other`, a value that `set_like_len` takes, has each item of the view,
        `False` otherwise, as `all_contained_in` finds it."""
        raise NotImplementedError

    def __eq__(self, other: object) -> bool:
        return set_like_len(other) == self.d.used and self.within(other)

    def __le__(self, other: object) -> object:
        n = set_like_len(other)
        if n < 0:
            return NotImplemented
        return self.d.used <= n and self.within(other)

    def __lt__(self, other: object) -> object:
        n = set_like_len(other)
        if n < 0:
            return NotImplemented
        return self.d.used < n and self.within(other)

    def __ge__(self, other: object) -> object:
        n = set_like_len(other)
        if n < 0:
            return NotImplemented
        return self.d.used >= n and holds_all(self, other)

    def __gt__(self, other: object) -> object:
        n = set_like_len(other)
        if n < 0:
            return NotImplemented
        return self.d.used > n and holds_all(self, other)


class DictKeys[K, V](DictSetView[K, V, K]):
    """The view of the keys of a `dict`."""

    def __contains__(self, x: K) -> bool:
        return x in self.d

    def contains_object(self, key: object) -> bool:
        return self.d.contains_object(key)

    def type_name(self) -> str:
        return "dict_keys"

    def __repr__(self) -> str:
        """The `repr` of a list of the keys, as `dictview_repr` gives it."""
        if in_repr(self):
            return "..."
        items = items_of(DictKeyIter(self.d))
        return during_repr(self, "dict_keys(" + repr(items) + ")")

    def iter(self) -> DictKeyIter[K, V]:
        return DictKeyIter(self.d)

    def reversed(self) -> DictRevKeyIter[K, V]:
        return DictRevKeyIter(self.d)

    def within(self, other: object) -> bool:
        it = DictKeyIter(self.d)
        found, key = it.next()
        while found:
            if not set_like_contains(other, key):
                return False
            found, key = it.next()
        return True


class DictValues[K, V](DictView[K, V]):
    """The view of the values of a `dict`."""

    def __contains__(self, x: V) -> bool:
        return self.holds(x)

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` outside the type of the values, which a `ValuesView` gives."""
        return self.holds(x)

    def holds[U](self, x: U) -> bool:
        """Returns `True` if a value is equal to `x`, `False` otherwise. The comparison has the
        value on the left. A value that is `x` itself is equal to it without the comparison."""
        it = DictValueIter(self.d)
        found, value = it.next()
        while found:
            if same(value, x) or value == x:
                return True
            found, value = it.next()
        return False

    def type_name(self) -> str:
        return "dict_values"

    def __repr__(self) -> str:
        if in_repr(self):
            return "..."
        items = items_of(DictValueIter(self.d))
        return during_repr(self, "dict_values(" + repr(items) + ")")

    def iter(self) -> DictValueIter[K, V]:
        return DictValueIter(self.d)

    def reversed(self) -> DictRevValueIter[K, V]:
        return DictRevValueIter(self.d)


class DictItems[K, V](DictSetView[K, V, tuple[K, V]]):
    """The view of the pairs of a `dict`."""

    def __contains__(self, x: tuple[K, V]) -> bool:
        """Returns `True` if the `dict` has the key of `x` with a value equal to the value of `x`,
        `False` otherwise, as `dictitems_contains` gives."""
        key, y = x
        return self.has_pair(key, y)

    def contains_object(self, x: object) -> bool:
        """`x in self`, for an `x` that is not a pair of the types of the view, which an
        `Iterable` gives. A value that is not a tuple of two items is not in the view, as in
        `dictitems_contains`."""
        if isinstance(x, tuple) and len(x) == 2:
            key, y = x
            return self.contains_pair(key, y)
        return False

    def contains_pair(self, key: object, x: object) -> bool:
        """Returns `True` if the view has the pair `(key, x)`, of any types, `False` otherwise. An
        `ItemsView` calls it with a pair outside the type of its pairs."""
        return self.has_pair(key, x)

    def has_pair[A, B](self, key: A, x: B) -> bool:
        """Returns `True` if the `dict` has `key` with a value equal to `x`, `False` otherwise."""
        ix = self.d.find(key, hash_of(key))
        if ix < 0:
            return False
        value = array_get(self.d.value_array, ix)
        return same(value, x) or value == x

    def type_name(self) -> str:
        return "dict_items"

    def __repr__(self) -> str:
        if in_repr(self):
            return "..."
        items = items_of(DictItemIter(self.d))
        return during_repr(self, "dict_items(" + repr(items) + ")")

    def iter(self) -> DictItemIter[K, V]:
        return DictItemIter(self.d)

    def reversed(self) -> DictRevItemIter[K, V]:
        return DictRevItemIter(self.d)

    def within(self, other: object) -> bool:
        it = DictItemIter(self.d)
        found, item = it.next()
        if isinstance(other, DictItems):
            while found:
                key, value = item
                if not other.contains_pair(key, value):
                    return False
                found, item = it.next()
            return True
        while found:
            if not set_like_contains(other, item):
                return False
            found, item = it.next()
        return True


def set_like_len(other: object) -> int:
    """The size of `other` when it is a `set`, a `frozenset` or a view of the keys or of the pairs
    of a `dict`, and -1 otherwise."""
    if isinstance(other, Set):
        return other.__len__()
    if isinstance(other, FrozenSet):
        return other.__len__()
    if isinstance(other, DictSetView):
        return other.__len__()
    return -1


def set_like_contains(other: object, x: object) -> bool:
    """Returns `True` if `other`, a value that `set_like_len` takes, has `x`, `False` otherwise."""
    if isinstance(other, Set):
        return other.find_object(x, hash_of(x)) >= 0
    if isinstance(other, FrozenSet):
        return other.body().find_object(x, hash_of(x)) >= 0
    if isinstance(other, DictKeys):
        return other.contains_object(x)
    # A pair of a view of the pairs is a `tuple` of two items, which the prelude cannot take apart
    # in a value of any type.
    stop_unsupported(
        "a comparison of a view of the keys and a view of the pairs of a dict"
    )


def holds_all(view: object, other: object) -> bool:
    """Returns `True` if `view`, a value that `set_like_len` takes, has each item of `other`,
    another such value, `False` otherwise, as `all_contained_in` finds it."""
    if isinstance(other, DictSetView):
        return other.within(view)
    if isinstance(other, FrozenSet):
        return holds_all(view, other.set_object())
    if not isinstance(other, Set):
        return False
    # The loop follows `setiter_iternext`, which raises at a change of the size.
    used = other.__len__()
    i = other.next_slot(0)
    while i >= 0:
        if not set_like_contains(view, other.slot_object(i)):
            return False
        if other.__len__() != used:
            raise RuntimeError("Set changed size during iteration")
        i = other.next_slot(i + 1)
    return True


def difference_keys[K, V](s: Set[K], d: Dict[K, V]) -> Set[K]:
    """The items of `s` that are not keys of `d`, as `set_difference` gives them for a `dict`. A
    copy of a `set` with more than 4 times the keys of `d` loses each key of `d`, which goes to
    `hash` again."""
    if s.used // 4 > d.used:
        return s.difference_iter(d.iter())
    result: Set[K] = Set()
    i = s.next_slot(0)
    while i >= 0:
        key = array_get(s.keys, i)
        h = array_get(s.hashes, i)
        if d.find(key, h) < 0:
            result.add_entry(key, h)
        i = s.next_slot(i + 1)
    return result


def toggle_keys[K, V](s: Set[K], d: Dict[K, V]) -> None:
    """Removes each key of `d` that `s` has, and puts in the others, with the hashes that `d`
    keeps, as `set_symmetric_difference_update_dict` does. A method of a key may change `d`, so
    each step reads the entries of `d` again, as `_PyDict_Next` does."""
    i = d.next_entry(0)
    while i >= 0:
        key = array_get(d.key_array, i)
        h = array_get(d.hashes, i)
        if not s.discard_entry(key, h):
            s.add_entry(key, h)
        i = d.next_entry(i + 1)


def items_xor[K, V](a: Dict[K, V], b: Dict[K, V]) -> Set[tuple[K, V]]:
    """The pairs of one `dict` alone, as `dictitems_xor` gives them. A copy of `a` loses each
    pair that `b` also has, and the result takes the other pairs of `b` and then the pairs of
    the copy. A method of a key may change `b`, so each step reads the entries of `b` again."""
    rest = a.copy()
    result: Set[tuple[K, V]] = Set()
    i = b.next_entry(0)
    while i >= 0:
        key = array_get(b.key_array, i)
        h = array_get(b.hashes, i)
        value = array_get(b.value_array, i)
        ix = rest.find(key, h)
        equal = False
        if ix >= 0:
            kept = array_get(rest.value_array, ix)
            equal = same(kept, value) or kept == value
        if equal:
            if rest.remove_hashed(key, h) < 0:
                raise KeyError(key)
        else:
            result.add((key, value))
        i = b.next_entry(i + 1)
    return result.from_iter(DictItemIter(rest))


def keys_into[K, V](s: Set[K], d: Dict[K, V]) -> Set[K]:
    """Puts the keys of `d` in `s`, in order, with the hashes that `d` keeps, and gives `s`, as
    `set_update_dict` does. A method of a key may change `d`, so each step reads the entries of
    `d` again, as `_PyDict_Next` does."""
    s.presize(d.used)
    i = d.next_entry(0)
    while i >= 0:
        s.add_entry(array_get(d.key_array, i), array_get(d.hashes, i))
        i = d.next_entry(i + 1)
    return s


def fromkeys_dict[K, V, W](d: Dict[K, V], other: Dict[K, W], value: V) -> Dict[K, V]:
    """Puts each key of `other` in `d` with `value`, with the hashes that `other` keeps, and gives
    `d`, as `dict_dict_fromkeys` does. The table of `d` grows first to take the keys of `other`. A
    method of a key may change `other`, so each step reads the entries of `other` again."""
    d.resize((other.used * 3 + 1) // 2, other.unicode)
    i = other.next_entry(0)
    while i >= 0:
        d.insert(array_get(other.key_array, i), array_get(other.hashes, i), value)
        i = other.next_entry(i + 1)
    return d


def fromkeys_set[K, V](d: Dict[K, V], s: Set[K], value: V) -> Dict[K, V]:
    """Puts each item of `s` in `d` with `value`, in the order of the slots of `s`, with the hashes
    that `s` keeps, and gives `d`, as `dict_set_fromkeys` does. The table of `d` grows first to take
    the items of `s`, as a table for keys of any type. A method of an item may change `s`, so each
    step reads the slots of `s` again."""
    d.resize((s.used * 3 + 1) // 2, False)
    i = s.next_slot(0)
    while i >= 0:
        d.insert(array_get(s.keys, i), array_get(s.hashes, i), value)
        i = s.next_slot(i + 1)
    return d
