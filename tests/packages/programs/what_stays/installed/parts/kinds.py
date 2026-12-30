"""Methods that somebody calls without their name in the package."""

from abc import ABC, abstractmethod
from collections.abc import Iterable, Iterator, Set
from enum import Enum
from typing import Protocol, runtime_checkable

__all__ = ["Color", "Square"]


class Color(Enum):
    RED = "red"
    OTHER = "other"

    @classmethod
    def _missing_(cls, value: object) -> "Color":
        return cls.OTHER


class Names(Set[str]):
    made = 0

    def __init__(self, names: Iterable[str]) -> None:
        self.names = list(names)

    @classmethod
    def _from_iterable(cls, names: Iterable[str]) -> "Names":
        cls.made += 1
        return cls(names)

    def __contains__(self, name: object) -> bool:
        return name in self.names

    def __iter__(self) -> Iterator[str]:
        return iter(self.names)

    def __len__(self) -> int:
        return len(self.names)


@runtime_checkable
class Closes(Protocol):
    def close(self) -> None: ...

    def lock(self) -> None: ...


class Door:
    def close(self) -> None:
        pass

    def lock(self) -> None:
        pass


class Wall:
    def close(self) -> None:
        pass


def closes(thing: object) -> bool:
    return isinstance(thing, Closes)


class Shape(ABC):
    @abstractmethod
    def area(self) -> float: ...

    @abstractmethod
    def corners(self) -> int: ...


class Square(Shape):
    def __init__(self, side: float) -> None:
        self.side = side

    def area(self) -> float:
        return self.side**2

    def corners(self) -> int:
        return 4
