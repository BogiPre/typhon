"""Annotations can be read, and not changed."""

from typing import get_type_hints


class Point:
    x: int = 0


def move(point: Point) -> None: ...


move.__annotations__ = {}
del move.__annotations__
print(get_type_hints(Point, {}))
