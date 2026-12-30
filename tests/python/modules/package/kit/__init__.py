"""A package that shows what is inside of it."""

import math

from . import numbers
from .inner import deep
from .numbers import LIMIT, double as twice

__version__ = "1.2"
__all__ = ["twice", "deep", "area"]


def area(radius: float) -> float:
    return math.pi * radius**2


print("the package starts")
