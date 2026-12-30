"""Numbers."""

from math import floor
from string import digits

LIMIT = 100
RATE: float = 0.5
NAMES = ["a", "b"]
_secret = 3
count = 0


def double(n: int) -> int:
    global count
    count += 1
    return n * 2 + _secret - 3


def limit() -> int:
    return LIMIT
