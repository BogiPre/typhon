"""Annotations of functions and classes as values."""

import functools
from dataclasses import dataclass, field, fields
from typing import Annotated, Any, Callable, ClassVar, Literal, NamedTuple, NotRequired, Optional, Required, TypedDict
from typing import get_type_hints
from annotationlib import Format, get_annotations


class Point:
    x: int = 0
    y: "float" = 0.0
    near: "list[Point]" = []
    count: ClassVar[int] = 0

    def move(self, by: int, *rest: str, fast: bool = False, **more: "Any") -> "Point":
        return self


class Deep(Point):
    z: Annotated[int, "deep"] = 1


def plain(a: int, b: str = "") -> None: ...


def other(*, key: Callable[[int], str], kind: Literal["a", "b"]) -> Optional[Point]:
    return None


print(Point.__annotations__)
print(Deep.__annotations__)
print(Point.move.__annotations__)
print(plain.__annotations__, other.__annotations__)
print(get_type_hints(Point))
print(get_type_hints(Deep))
print(get_type_hints(Deep, include_extras=True))
print(get_type_hints(Point.move))
print(get_type_hints(plain))
print(get_annotations(Deep), get_annotations(Point, format=Format.STRING))
print(get_annotations(other, format=Format.STRING))
print(get_annotations(Point.move, eval_str=True))


class Row(NamedTuple):
    name: str
    next: "Row | None" = None


class Options(TypedDict, total=False):
    size: Required[int]
    color: "str"


class More(Options):
    extra: NotRequired[bool]


print(Row.__annotations__, get_type_hints(Row))
print(Options.__annotations__)
print(More.__annotations__)
print(get_type_hints(More), get_type_hints(More, include_extras=True))


@dataclass
class Item:
    name: str
    price: float
    tags: list[str] = field(default_factory=list)
    parent: "Item | None" = None


for one in fields(Item):
    print(one.name, one.type)
print([one.name for one in fields(Item) if one.type is str or one.type is float])
for name, hint in get_type_hints(Item).items():
    print(name, hint, hint is str)
