from __future__ import annotations

import typing as t
from dataclasses import dataclass

if t.TYPE_CHECKING:
    import numpy as np


@dataclass
class Box:
    width: float
    height: float = 1.0

    def area(self) -> float:
        return self.width * self.height

    def as_array(self) -> np.ndarray:
        from numpy import array

        return array([self.width, self.height])


unit = Box(1.0)
