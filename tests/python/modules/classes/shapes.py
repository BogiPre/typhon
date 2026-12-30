"""Classes of all kinds."""

import math
from abc import ABC, abstractmethod
from dataclasses import dataclass, field
from enum import Enum, IntEnum, IntFlag, StrEnum, auto
from functools import cached_property
from typing import ClassVar, NamedTuple


class Color(Enum):
    """A color."""

    RED = "r"
    GREEN = "g"

    @property
    def other(self) -> "Color":
        return Color.GREEN if self is Color.RED else Color.RED


class Level(IntEnum):
    LOW = 1
    HIGH = 5


class Word(StrEnum):
    YES = auto()
    NO = auto()


class Access(IntFlag):
    READ = 1
    WRITE = 2


class Pair(NamedTuple):
    """Two things."""

    left: int
    right: str = "x"

    def both(self) -> str:
        return f"{self.left}{self.right}"


class Tree(NamedTuple):
    name: str
    parts: "list[Tree]" = []


@dataclass
class Point:
    """A place."""

    x: float
    y: float = 0.0
    tags: list[str] = field(default_factory=list)

    def length(self) -> float:
        """How far it is from the start."""
        return math.hypot(self.x, self.y)

    def __add__(self, other: "Point") -> "Point":
        return Point(self.x + other.x, self.y + other.y)

    def __neg__(self) -> "Point":
        return Point(-self.x, -self.y, self.tags)


@dataclass(frozen=True, order=True)
class Version:
    major: int
    minor: int = 0

    def next(self) -> "Version":
        return Version(self.major, self.minor + 1)


@dataclass(eq=False)
class Mark:
    name: str


class Shape(ABC):
    """Something with an area."""

    sides: ClassVar[int] = 0

    def __init__(self, name: str) -> None:
        self.name = name

    @abstractmethod
    def area(self) -> float: ...

    @property
    def title(self) -> str:
        """The name for people."""
        return self.name.title()

    @title.setter
    def title(self, value: str) -> None:
        self.name = value.lower()

    @classmethod
    def unit(cls) -> "Shape":
        return Square(1.0)

    @staticmethod
    def count(shapes: "list[Shape]", start: int = 0) -> int:
        """How many there are."""
        return len(shapes) + start

    def __len__(self) -> int:
        return len(self.name)

    def __str__(self) -> str:
        return f"<{self.name}>"


class Solid(ABC):
    @abstractmethod
    def volume(self) -> float: ...

    @abstractmethod
    def edges(self) -> int: ...


class Square(Shape):
    sides = 4

    def __init__(self, size: float, *, parts: list[int] | None = None) -> None:
        super().__init__("square")
        self.size = size
        self.parts: list[int] = parts or []

    def area(self) -> float:
        return self.size**2

    @cached_property
    def half(self) -> "Square":
        return Square(self.size / 2)


class Circle(Shape):
    def __init__(self) -> None:
        super().__init__("circle")

    def area(self) -> float:
        return math.pi


class Tile(Square):
    def __init__(self, size: float) -> None:
        super().__init__(size)
        self.__edge = size * 4

    @property
    def edge(self) -> float:
        return self.__edge


class _Filled[T](Square):
    def __init__(self, size: float, item: T) -> None:
        super().__init__(size)
        self.item = item


class Counter:
    step = 1
    name = "counter"

    def __init__(self, step: int | None = None) -> None:
        if step is not None:
            self.step = step


class Quick(Counter):
    step = 10
    limit: int = -5


@dataclass
class Amount:
    value: float
    unit: str = "m"
    places: int = 1 + 1
    text: str = field(init=False, default="")

    def __post_init__(self) -> None:
        self.text = f"{self.value:.{self.places}f} {self.unit}"

    def __repr__(self) -> str:
        return self.text

    def __int__(self) -> int:
        return int(self.value)

    def __pos__(self) -> "Amount":
        return self


@dataclass
class Weight(Amount):
    unit: str = "kg"
    lowest: int = -1


class Label:
    def __init__(self, text: str) -> None:
        self.text = text

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, Label):
            return NotImplemented
        return self.text == other.text

    def __ne__(self, other: object) -> bool:
        return not isinstance(other, Label) or self.text != other.text


class Table:
    class Row:
        def __init__(self, items: list[int]) -> None:
            self.items = items

    def __init__(self) -> None:
        self.rows: dict[str, Table.Row] = {}

    def __getitem__(self, name: str) -> "Table.Row":
        return self.rows[name]

    def __setitem__(self, name: str, row: "Table.Row") -> None:
        self.rows[name] = row

    def __delitem__(self, name: str) -> None:
        del self.rows[name]

    def __contains__(self, name: str) -> bool:
        return name in self.rows

    def __bool__(self) -> bool:
        return bool(self.rows)

    def __call__(self, count: int = 1) -> int:
        return count * len(self.rows)

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Table) and len(self.rows) == len(other.rows)

    def __lt__(self, other: "Table") -> bool:
        return len(self.rows) < len(other.rows)

    def __mul__(self, count: int) -> int:
        return len(self.rows) * count

    def __rmul__(self, count: int) -> int:
        return count + len(self.rows)

    def __repr__(self) -> str:
        return f"Table({len(self.rows)})"


class Node:
    def __init__(self, value: int, after: "Node | None" = None) -> None:
        self.value = value
        self.after = after


ORIGIN = Point(0.0)
BEST: Color = Color.GREEN


def make_shape(size: float | None) -> Shape:
    return Square(2.0) if size is None else Square(size)


def areas(shapes: list[Shape]) -> dict[str, float]:
    return {shape.name: shape.area() for shape in shapes}


def paint(color: Color, access: Access, level: Level, word: Word) -> tuple[Color, Access, Level, Word]:
    return color.other, access | Access.WRITE, Level.HIGH if level is Level.LOW else level, Word(word.value)


def swap(pair: Pair) -> Pair:
    return Pair(pair.right.count("x"), str(pair.left))


def move(points: list[Point], by: float) -> None:
    for point in points:
        point.x += by


def newest(versions: list[Version]) -> Version | None:
    return max(versions, default=None)


def chain(count: int) -> Node | None:
    node: Node | None = None
    for value in range(count):
        node = Node(value, node)
    return node


def tiles() -> list[Shape]:
    return [Square(1.0), Tile(2.0), Circle()]


def filled() -> Shape:
    return _Filled(3.0, "a")


def same(value: Color | Point | Pair | int | None) -> Color | Point | Pair | int | None:
    return value


def describe(value: Point | Pair | Color | int) -> str:
    match value:
        case Point(x=x):
            return f"point {x}"
        case Pair(left):
            return f"pair {left}"
        case Color():
            return value.name
        case _:
            return "number"


def names(trees: list[Tree]) -> list[str]:
    return [name for tree in trees for name in [tree.name, *names(tree.parts)]]
