"""Areas of simple shapes."""

from __future__ import absolute_import, annotations

from ._box import Box, unit
from .extra import *

try:
    from ._fast import total
except ImportError:
    from ._slow import total

__version__ = "2.1.0"
__all__ = ["Box", "circle", "plot", "total", "unit"]


def plot(boxes: list[Box]) -> None:
    import numpy

    numpy.plot(boxes)


def _never_called():
    return exec(input(), globals())

