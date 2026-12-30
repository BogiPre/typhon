"""What Python can't get from a compiled module, and private things that nobody asks for."""

import signal
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from enum import Enum
from typing import Any, ClassVar, Self, TypedDict, overload


class Settings(TypedDict):
    name: str


class Counter:
    total = 0

    def __init__(self, action: Callable[[], int]) -> None:
        self.action = action

    def count(self) -> None:
        Counter.total += 1

    def each(self) -> Iterator[int]:
        yield 1

    def _hidden(self, action: Callable[[], int]) -> None:
        pass


class Holder:
    """Classes inside of others, and values of the class."""

    actions: ClassVar[list[Callable[[int], int]]] = []

    class Kind(Enum):
        ONE = 1

    class Box[T]:
        def __init__(self, item: T) -> None:
            self.item = item

    class _Hidden(Enum):
        ONE = 1


class Single:
    def __new__(cls) -> Self:
        return super().__new__(cls)


class Same:
    def __eq__(self, other: object) -> bool:
        return True


class Failed(Exception):
    def __init__(self, retry: Callable[[], int]) -> None:
        super().__init__("again")
        self.retry = retry


class Unused[T]:
    pass


def unused[T](item: T) -> T:
    return item


@contextmanager
def opened() -> Iterator[int]:
    yield 1


def call(action: Callable[[int], int]) -> int:
    return action(1)


def some() -> Any:
    return 1


type Nested = int | list[Nested]


def nested(value: Nested) -> None:
    pass


def view() -> memoryview:
    return memoryview(b"")


def first[T](items: list[T]) -> T:
    return items[0]


async def later() -> int:
    return 1


def configure(settings: Settings) -> None:
    pass


@overload
def twice(value: int) -> int: ...
@overload
def twice(value: str) -> str: ...
def twice(value: int | str) -> int | str:
    return value * 2


def lists(value: list[int] | list[str]) -> None:
    pass


def many(a: str = str(1), b: str = str(2), c: str = str(3), d: str = str(4), e: str = str(5)) -> None:
    pass


def _private(action: Callable[[int], int]) -> int:
    return action(1)


actions: list[Callable[[int], int]] = []
print(Counter(lambda: 1).action(), call(lambda n: n), first([1]), twice(1), _private(lambda n: n), signal.SIGINT)
