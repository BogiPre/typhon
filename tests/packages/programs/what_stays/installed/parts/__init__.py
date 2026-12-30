"""Statements next to others that can go."""

from . import core
from .kinds import *
from .shapes import area, volume, weight

__all__ = ["area", "kinds", "volume", "weight"]

a = 1; b = 2
_first = (second := 5)
if core.REG:
    q={
        "a": 1,
    }
    table = {"a": 2}
    x=1


class Shown:
    @staticmethod
    def unused() -> int:
        return 1

    @property
    def size(self) -> int:
        return 2

    @size.setter
    def size(self, value: int) -> None:
        print("never")

    def text(self, number: int) -> str:
        return f"<{number}>"


class OnlyUnused:
    @property
    def unused(self) -> int:
        return 1


def shown(number: int) -> str:
    return Shown().text(number) + OnlyUnused().__class__.__name__
