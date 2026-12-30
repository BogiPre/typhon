"""Functions without types that somebody else calls."""
from typing import Callable


def run(f: Callable[[int], object]) -> None:
    print(f(3))


def show(n):
    print("show", n)


run(show)
run(lambda n: n + 1)
