"""Functions and classes whose definition does something, under names that the library also has."""

from collections.abc import Callable

from . import registry


def field(name: str) -> str:
    return registry.add(f"field {name}")


def unique(function: Callable[[], int]) -> Callable[[], int]:
    registry.add("unique")
    return function


_name = field("of a module")


@unique
def _nobody() -> int:
    return 1


def _with_default(name: str = field("of a default")) -> str:
    return name


class _Holder:
    name = field("of a class")


class _Method:
    def take(self, name: str = field("of a method")) -> str:
        return name


class Base:
    def __init_subclass__(cls) -> None:
        registry.add("below")


class _Below(Base):
    pass


class _FurtherBelow(_Below):
    pass


registry.count_one()
