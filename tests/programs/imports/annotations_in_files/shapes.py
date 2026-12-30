"""Annotations that only make sense in this file."""

from __future__ import annotations

from dataclasses import dataclass, fields
from typing import Generic, TypeVar, get_type_hints

T = TypeVar("T")


class Base(Generic[T]):
    first: list[T] | None = None


@dataclass
class Shape:
    name: str
    parent: Shape | None = None
    parts: list[Part] | None = None


@dataclass
class Part:
    number: int


def area(shape: Shape, scale: "float" = 1.0) -> Part:
    return Part(int(scale))


def describe() -> None:
    print(get_type_hints(Shape))
    print([(field.name, field.type) for field in fields(Shape)])
