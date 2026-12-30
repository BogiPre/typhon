"""Asking for annotations changes nothing for values that can be anything."""

from types import SimpleNamespace


def middle(values: list[int], name: str = "") -> int | None:
    return values[0] if name else None


print(middle.__annotations__)

options = SimpleNamespace(run=lambda x: x + 1, size=2)
options.size += 1
print(options.size, options.run(1))
