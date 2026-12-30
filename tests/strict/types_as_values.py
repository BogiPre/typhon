"""What a type that is written out can raise is known before the program runs."""

from collections.abc import Callable, Iterable
from dataclasses import dataclass, fields
from typing import Annotated, Any, Dict, Literal, Optional, Union, get_type_hints
import typing


class Box[T]: ...


class Point:
    x: int = 0
    near: "list[Point] | None" = None


@dataclass
class Item:
    name: str
    tags: list[str]
    parent: "Item | None" = None


def f(a: Point, b: Optional[int], c: Union[int, str], d: Literal["a", 2], e: Callable[[int], str]) -> Box[int]:
    return Box()


kinds: list[Any] = [int | None, Point | None, list[Point], dict[str, list[int]] | None, Box[int], tuple[int, ...]]
print(kinds)
print(Optional[int], Union[int, str], Literal["a"], Dict[str, int], Annotated[int, "x"], Iterable[int])
print(Callable[[int], str], typing.Callable[..., None], typing.Tuple[int, str], typing.ClassVar[int])
print(f.__annotations__, Point.__annotations__)
print(get_type_hints(Item))
print([(field.name, field.type) for field in fields(Item)])
