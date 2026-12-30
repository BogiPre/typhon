"""Functions that say no at the border."""

from dataclasses import dataclass
from enum import Enum
from typing import NamedTuple


class Color(Enum):
    RED = 1


class Pair(NamedTuple):
    left: int
    right: float


@dataclass
class Point:
    x: float

    def __add__(self, other: "Point") -> "Point":
        return Point(self.x + other.x)

    def scale(self, by: float) -> None:
        self.x *= by


@dataclass
class Sum:
    value: int
    most: int = 10 * 10


class Card:
    def __init__(self, value: int) -> None:
        self.value = value

    def __eq__(self, other: "Card") -> bool:
        return self.value == other.value


class Open:
    def __init__(self) -> None:
        self.name = "open"


LIMIT = 3
_kept: list[list[int]] = []
_table: dict[str, int] = {}


def number(n: int) -> int:
    return n


def real(x: float) -> float:
    return x


def text(s: str) -> str:
    return s


def data(b: bytes) -> bytes:
    return b


def choice(value: int | str | list[int] | None) -> None:
    pass


def items(all: list[int]) -> None:
    pass


def table(all: dict[str, list[float]]) -> None:
    pass


def pair(both: tuple[int, str]) -> None:
    pass


def named(both: Pair) -> None:
    pass


def color(one: Color) -> None:
    pass


def point(one: Point) -> None:
    pass


def points(all: list[Point]) -> None:
    pass


def numbers(all: set[int]) -> None:
    pass


def room(all: bytearray) -> None:
    pass


def rest(*all: int, **more: str) -> None:
    pass


def keep(row: list[int]) -> None:
    _kept.append(row)


def keep_all(rows: list[list[int]]) -> None:
    _kept.extend(rows)


def keep_one(found: dict[str, list[int]]) -> None:
    _kept.append(found["a"])


def keep_and_return(row: list[int]) -> list[int]:
    _kept.append(row)
    return row


def table_of(n: int) -> dict[str, int]:
    _table[str(n)] = n
    return _table


def large(n: int) -> list[int]:
    return [n * n]


def deep(n: int) -> int:
    return deep(n + 1) + 1 if n >= 0 else 0


calls = 0


def called() -> int:
    global calls
    calls += 1
    return calls


def both(numbers: list[int], texts: list[str]) -> int:
    return len(numbers) + len(texts)


class Moody:
    """Something that can't be in a dictionary any more after a while."""

    def __init__(self) -> None:
        self.is_bad = False

    def __hash__(self) -> int:
        if self.is_bad:
            raise ValueError("not now")
        return 1


def spoil(all: dict[Moody, int], key: Moody) -> int:
    all[key] = 1
    key.is_bad = True
    return 1


_view: list[memoryview] = []


def keep_view(data: memoryview) -> None:
    _view.append(data)


def kept_view() -> int:
    return sum(_view[-1])


def stop(data: memoryview) -> None:
    error: Exception = FileNotFoundError(2, "a") if len(data) > 0 else ValueError()
    error.args = (2,)
