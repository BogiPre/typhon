"""How types look as values, above all `None` inside of them and classes of `types` and `enum`."""

import collections.abc as abc
import enum
import re
import types
import typing
from typing import Any


def show(*forms: Any) -> None:
    print(*[repr(form) for form in forms], sep=" ; ")


# Some take `None` as it is, others make a class out of it.
show(list[None], tuple[int, None], dict[str, None] | None, type[None], list[type(None)], dict[str, type(None)] | None)
show(typing.List[None], typing.Dict[str, None], typing.Tuple[int, None], typing.Type[None], typing.Final[None])
show(typing.Union[int, None], typing.Union[None, int], None | int, typing.Optional[None], typing.ClassVar[None])
show(typing.Literal[None], typing.Literal[None] | None, typing.Annotated[None, 3], typing.Annotated[int, None])
show(abc.Callable[[int], None], abc.Callable[[None], int], abc.Callable[..., None])
show(typing.Callable[[int], None], typing.Callable[[None], None], typing.Callable[..., None])
show(abc.Callable[[int], None].__args__, typing.Callable[[int], None].__args__)

show(abc.Generator[int, str, None], abc.Coroutine[int, str, None], abc.AsyncGenerator[int, None], abc.Iterator[int])
show(typing.Generator[int], typing.ContextManager[int], tuple[int, ...], tuple[()])
show(typing.get_origin(typing.Generator[int, None, None]), typing.get_origin(typing.AsyncGenerator[int, None]))
show(typing.get_origin(typing.Coroutine[int, None, None]))

show(types.EllipsisType, int | types.EllipsisType, list[types.EllipsisType])
show(types.MappingProxyType[str, int], list[types.MappingProxyType[str, int]])
show(enum.Enum, enum.Enum | None, list[enum.Enum], enum.IntEnum | int, typing.Optional[enum.Flag])
show(range | None, list[range], int | range)
show(re.Pattern[str], re.Match[str] | None)
