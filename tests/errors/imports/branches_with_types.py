"""A type from one branch and a value from the other are too much for one name."""

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Iterable
else:
    Iterable = object


def total(numbers: "Iterable[int]") -> int:
    return 1


print(total([1, 2]))
