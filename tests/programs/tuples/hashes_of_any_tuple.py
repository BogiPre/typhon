"""The hash of a named tuple with anything in it, when only `Any` is known about it."""

from typing import Any, NamedTuple


class Key(NamedTuple):
    owner: Any
    number: int = 1


def hashed(value: Any) -> Any:
    return hash(value)


def hashed_tuple(value: Any) -> int:
    return hash(value) if isinstance(value, tuple) else 0


key = Key("a")
print(hashed(key) == hash(("a", 1)), hashed((1, "a")) == hash((1, "a")), hashed(1) == hash(1))
print(hashed_tuple(key) == hash(("a", 1)), hashed_tuple([1]))
print({key: 2}[key], key in {key}, Key("b") in {key}, list[int])
