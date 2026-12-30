"""Where annotations are missing, or are none."""

import functools
from annotationlib import get_annotations
from typing import Callable, Literal, get_type_hints


@functools.lru_cache
def cached(x: int) -> "str":
    return ""


def wrap[**P, T](function: Callable[P, T]) -> Callable[P, T]:
    @functools.wraps(function)
    def inner(*args: P.args, **kwargs: P.kwargs) -> T:
        return function(*args, **kwargs)
    return inner


@wrap
def wrapped(a: int, b: str) -> bytes:
    return b""


class Empty: ...


print(wrapped.__annotations__, get_type_hints(cached), get_annotations(cached))
print(Empty.__annotations__, get_type_hints(Empty), get_annotations(Empty))
print(getattr(Empty, "__annotations__", None), getattr(wrapped, "__annotations__", {}), getattr(int, "__annotations__", "none"))
print(getattr(Empty, "__annotations__"), hasattr(Empty, "__annotations__"), hasattr(int, "__annotations__"), hasattr(wrapped, "__annotations__"))
print(get_type_hints(int), get_annotations(int), get_annotations(len))


def attempt(what: Callable[[], object]) -> None:
    try:
        print(what())
    except Exception as error:
        print(type(error).__name__, error)


attempt(lambda: cached.__annotations__)
attempt(lambda: len.__annotations__)
attempt(lambda: int.__annotations__)
attempt(lambda: Exception.__annotations__)
attempt(lambda: dict.__annotations__)


class Early:
    a: "Late | None" = None
    b: Literal["Later"] = "Later"


attempt(lambda: get_type_hints(Early))


class Late: ...


attempt(lambda: get_type_hints(Early))


class Later: ...
