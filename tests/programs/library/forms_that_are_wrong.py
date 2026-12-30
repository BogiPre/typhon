"""What `typing` says about too many types, too few, or the wrong ones."""

from typing import Any, Callable, ClassVar, Concatenate, ContextManager, Final, Generator, Generic, Hashable, Mapping
from typing import Optional, ParamSpec, Protocol, ReadOnly, Required, TypeGuard, TypeVar, TypeVarTuple, Unpack

P = ParamSpec("P")
T = TypeVar("T")
K = TypeVar("K")
Ts = TypeVarTuple("Ts")


def attempt(what: Callable[[], object]) -> None:
    try:
        print(what())
    except TypeError as error:
        print("TypeError:", error)


attempt(lambda: Concatenate[int, P])
attempt(lambda: Concatenate[int, ...])
attempt(lambda: Concatenate[int])
attempt(lambda: Concatenate[int, T])
attempt(lambda: Generic[T, K])
attempt(lambda: Generic[T, Unpack[Ts]])
attempt(lambda: Generic[int])
attempt(lambda: Generic[T, K, T])
attempt(lambda: Protocol[T])
attempt(lambda: Protocol[T, int])
attempt(lambda: Generator[int, str])
attempt(lambda: Generator[int, str, bytes, int])
attempt(lambda: ContextManager[int, bool])
attempt(lambda: Mapping[int])
attempt(lambda: Hashable[int])
attempt(lambda: Optional[int, str])
attempt(lambda: Callable[int, str])
attempt(lambda: Callable[[int]])
attempt(lambda: Required[int, str])
attempt(lambda: ReadOnly[int, str])
attempt(lambda: TypeGuard[int, str])
attempt(lambda: Final[int, str])
attempt(lambda: ClassVar[int, str])

# A type with variables wants one for each.
pair: Any = dict[T, K]
either: Any = T | K
attempt(lambda: pair[int])
attempt(lambda: pair[int, str, int])
attempt(lambda: either[int])
print(pair[int, str], either[int, str], pair[str, T])
