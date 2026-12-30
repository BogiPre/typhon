"""Annotations that are texts because of `from __future__ import annotations`."""

from __future__ import annotations
from dataclasses import dataclass, fields
from typing import get_type_hints


@dataclass
class A:
    x: int
    b: B | None = None
    c: "int | None" = None


@dataclass
class B:
    a: A


def f(a: A, b: "B") -> int: return 1


print([f.type for f in fields(A)], [f.type for f in fields(B)])
print(A.__annotations__, f.__annotations__)
print(get_type_hints(A), get_type_hints(f), get_type_hints(B))
