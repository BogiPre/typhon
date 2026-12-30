"""Functions that raise things."""

import json
import sys
from collections.abc import Callable
from dataclasses import dataclass


@dataclass
class Reason:
    code: int


class TooLarge(ValueError):
    """Something is too large."""

    def __init__(self, size: int, reason: Reason | None = None) -> None:
        super().__init__(f"{size} is too large")
        self.size = size
        self.reason = reason


class Missing(LookupError):
    pass


class VeryLarge(TooLarge):
    def __init__(self) -> None:
        super().__init__(10**6)
        self.extra = ["a"]


def item(items: list[int], index: int) -> int:
    return items[index]


def deep(count: int) -> int:
    if count == 0:
        raise Missing("nothing", "there")
    return deep(count - 1)


def check(size: int) -> int:
    if size > 100:
        raise VeryLarge()
    if size > 10:
        raise TooLarge(size, Reason(3))
    return size


def wrapped(text: str) -> int:
    try:
        return int(text)
    except ValueError as error:
        raise Missing(text) from error


def second(found: dict[str, int], name: str) -> int:
    try:
        return found[name]
    except KeyError:
        return 1 // found["zero"]


def opened(path: str) -> str:
    with open(path) as file:
        return file.read()


def leave(status: int | str) -> None:
    sys.exit(status)


def noted() -> None:
    error = TypeError("a note follows")
    error.add_note("first")
    error.add_note("third")
    raise error


def several() -> None:
    raise ExceptionGroup("two of them", [ValueError(1), TooLarge(20), ExceptionGroup("inner", [KeyError("k")])])


def sure(value: int) -> None:
    assert value > 0, f"{value} is not positive"


def parse(text: str) -> int:
    return int(json.loads(text))


def again(count: int) -> int:
    return again(count + 1) + 1 if count >= 0 else 0


def caught(size: int) -> str:
    try:
        check(size)
    except TooLarge as error:
        return f"{type(error).__name__} {error.size} {error}"
    return "fine"


def _call(function: Callable[[], int]) -> int:
    return function()


def by_call() -> int:
    return _call(lambda: 1 // len(sys.argv[0:0]))


def decoded(data: bytes) -> str:
    return data.decode()
