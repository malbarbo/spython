from collections.abc import Callable, Iterable
from typing import Generic, Protocol, TypeVar

_T = TypeVar("_T")
_K_co = TypeVar("_K_co", covariant=True)
_V_co = TypeVar("_V_co", covariant=True)

# `SupportsItems` of typeshed, whose `items` gives an `AbstractSet`. The file
# only goes through it.
class Items(Protocol[_K_co, _V_co]):
    def items(self) -> Iterable[tuple[_K_co, _V_co]]: ...

class _NodeInfo(Generic[_T]):
    node: _T
    npredecessors: int
    successors: list[_T]
    def __init__(self, node: _T) -> None: ...

class TopologicalSorter(Generic[_T]):
    _node2info: dict[_T, _NodeInfo[_T]]
    _ready_nodes: list[_T] | None
    _npassedout: int
    _nfinished: int
    def __init__(self, graph: Items[_T, Iterable[_T]] | None = None) -> None: ...
    def _get_nodeinfo(self, node: _T) -> _NodeInfo[_T]: ...
    def _find_cycle(self) -> list[_T] | None:
        stack: list[_T]
        itstack: list[Callable[[], _T]]
        seen: set[_T]
        node2stacki: dict[_T, int]
