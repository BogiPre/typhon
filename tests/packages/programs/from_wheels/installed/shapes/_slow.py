import sys
from collections.abc import Iterable

from ._box import Box


def total(boxes: Iterable[Box]) -> float:
    """The area of all boxes."""
    if sys.version_info >= (3, 8):
        boxes = list(boxes)
    return sum((box.area() for box in boxes), 0.0)
