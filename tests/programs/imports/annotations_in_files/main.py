"""Annotations of classes and functions in several files, where the same name means something else."""

from annotationlib import Format, get_annotations
from dataclasses import dataclass, fields
from typing import get_type_hints

import shapes
from shapes import Base, Shape, area


class Part:
    text: str = ""


@dataclass
class Named(Shape):
    label: "Part | None" = None
    other: "shapes.Part | None" = None


class Own(Base[int]):
    own: Part | shapes.Part | None = None


def join(a: Part, b: shapes.Part) -> "list[Shape]":
    return []


print(join.__annotations__, get_type_hints(join))
print(area.__annotations__, get_type_hints(area))
print(Shape.__annotations__, get_annotations(Shape, eval_str=True))
print(Own.__annotations__, get_type_hints(Own))
print(Named.__annotations__, get_type_hints(Named))
print([(field.name, field.type) for field in fields(Named)])
print(get_annotations(join, format=Format.STRING), get_annotations(area, format=Format.STRING))
shapes.describe()
