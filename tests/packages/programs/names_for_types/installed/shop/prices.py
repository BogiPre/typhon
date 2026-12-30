from __future__ import annotations

from typing import *

if TYPE_CHECKING:
    from . import Priced


def total(items: Iterable[Priced], extra: Optional[List[int]] = None) -> int:
    return sum(item.price() for item in items) + sum(extra or [])
