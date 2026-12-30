"""Only functions, classes and modules have annotations."""

from annotationlib import get_annotations
from typing import get_type_hints


class Point:
    x: int = 0


print(get_type_hints(3))
print(get_annotations("text"))
print(Point().__annotations__)
