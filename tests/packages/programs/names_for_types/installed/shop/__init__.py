from ._compat import Protocol, override
from ._models import *
from .prices import total

__all__ = ["Base", "Item", "Priced", "total", "override"]


class Priced(Protocol):
    def price(self) -> int: ...
