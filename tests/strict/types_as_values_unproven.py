"""Types that only the running program knows, and those that Python always refuses."""

from typing import Any, Callable, Generator, Optional


def maybe(kind: Any) -> Any:
    return Optional[kind]


print(maybe(int))
print(Optional[int, str])
print(Generator[int, None, None, None])
print(Callable[int])
