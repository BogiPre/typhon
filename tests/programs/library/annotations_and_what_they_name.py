"""Annotations with classes of the program: generic bases, a `range`, names that come later, and `None`."""

import enum
import re
from annotationlib import Format, get_annotations
from dataclasses import dataclass, fields
from types import NoneType
from typing import Generic, Literal, TypeVar, get_type_hints

T = TypeVar("T")


class First(Generic[T]):
    first: "list[T] | None" = None

    def same(self, value: T) -> T:
        return value


class Second(Generic[T]):
    def other(self, value: T) -> T:
        return value


class Both(Second[str], First[int]):
    both: int = 0


print(Both().same(1), Both().other("a"), Both.__annotations__, get_type_hints(Both))
print(Both.same.__annotations__, First.same.__annotations__)


def middle(values: range, kind: enum.Enum | None, found: re.Match[str] | None) -> NoneType: ...


print(middle.__annotations__, get_type_hints(middle))


def nothing(a: int | NoneType) -> None: ...


print(nothing.__annotations__)


def chosen(a: Literal["a", 2, None], b: Literal[True] | None, c: "Literal['x']" = "x") -> list["Later"]:
    return []


print(get_annotations(chosen, format=Format.STRING))


class Later: ...


print(chosen.__annotations__, get_type_hints(chosen))
print(get_annotations(chosen, eval_str=True))


@dataclass
class Tree:
    name: str
    left: "Tree | None" = None
    kind: Literal["a", "b"] = "a"


print([(field.name, field.type) for field in fields(Tree)])
