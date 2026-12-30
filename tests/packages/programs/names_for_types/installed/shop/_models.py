from abc import ABC, abstractmethod

import typing_extensions as te

from . import _compat

__all__ = ("Base", "Item")


class Base(ABC):
    @abstractmethod
    def price(self) -> int: ...


class Item(_compat.NamedTuple):
    name: str
    cents: int
    kind: _compat.Literal["new", "used"] = "new"

    def price(self) -> int:
        return self.cents // 2 if self.kind == "used" else self.cents

    def with_name(self, name: str) -> te.Self:
        return self._replace(name=name)


def _never(value: te.Annotated[int, "hidden"]) -> te.TypeForm:
    return te.evaluate_forward_ref(value)
