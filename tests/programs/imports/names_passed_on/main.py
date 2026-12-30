"""A file can pass on what it has imported itself, also names that are only for types."""

from __future__ import annotations

import compat
import compat as other
from compat import NamedTuple, Self, TypeVar, math, override, t
from everything import *
from kinds import *

if compat.TYPE_CHECKING:
    from compat import Literal, Sequence

T = TypeVar("T")


class Shape(compat.Protocol):
    def area(self) -> float: ...


class Square(NamedTuple):
    side: float

    def area(self) -> float:
        return self.side**2

    def twice(self) -> Self:
        return self._replace(side=self.side * 2)


class Named(other.ABC):
    @compat.abstractmethod
    def name(self) -> str: ...


class First(Named):
    @override
    def name(self) -> str:
        return "first"


def largest(shapes: Sequence[Shape], kind: Literal["area"] = "area") -> float:
    return max(shape.area() for shape in shapes)


def first(items: t.Iterable[T]) -> T | None:
    return next(iter(items), None)


print(largest([Square(2.0), Square(3.0)]), Square(1.0).twice(), First().name())
print(first("abc"), first([1]), other.cast(int, 3), math.floor(2.5), compat.math.ceil(2.5))
# `everything` has no `__all__`, but `kinds` has one.
print(sqrt(16.0), visible, string.digits, len("abc"))
print(_kept, one, two, three, sum([1, 2]))
