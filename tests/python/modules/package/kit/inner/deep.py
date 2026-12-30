from __future__ import annotations

from enum import Enum

import kit.numbers
import kit.numbers as same
from .. import numbers


class Size(Enum):
    _value_: int
    SMALL = numbers.LIMIT
    LARGE = same.LIMIT + kit.numbers.LIMIT


class Tree:
    def __init__(self, size: int) -> None:
        self.size = numbers.double(size)


def size_of(tree: Tree) -> Size:
    return Size.SMALL if tree.size < Size.SMALL.value else Size.LARGE


def grow(tree: Tree) -> Tree:
    tree.size += 1
    return tree
