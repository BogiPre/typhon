"""The names of `typing` for context managers, `type` statements and parameters."""

from types import TracebackType
from typing import ContextManager, ParamSpecArgs, ParamSpecKwargs, TypeAliasType

type Pair = tuple[int, int]


class Opened:
    def __init__(self, name: str) -> None:
        self.name = name

    def __enter__(self) -> int:
        print("in", self.name)
        return 3

    def __exit__(
        self, kind: type[BaseException] | None, error: BaseException | None, trace: TracebackType | None
    ) -> bool | None:
        print("out", self.name)
        return None


def use(manager: ContextManager[int]) -> int:
    with manager as value:
        print(value + 1)
    return 1


print(use(Opened("a")))
print(isinstance(Pair, TypeAliasType), Pair.__value__)
print(TypeAliasType, ParamSpecArgs, ParamSpecKwargs, ContextManager)
print(isinstance(Opened("b"), ContextManager))
