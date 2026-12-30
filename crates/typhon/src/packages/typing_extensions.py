"""What the package `typing_extensions` brings to older versions of Python. This one has it itself."""

from collections.abc import Buffer
from typing import (
    AbstractSet, Annotated, Any, AnyStr, AsyncContextManager, AsyncGenerator, AsyncIterable,
    AsyncIterator, Awaitable, BinaryIO, Callable, ClassVar, Collection, Concatenate, Container,
    Coroutine, Counter, DefaultDict, Deque, Dict, Final, FrozenSet, Generator, Generic, Hashable,
    IO, ItemsView, Iterable, Iterator, KeysView, List, Literal, LiteralString, Mapping,
    MappingView, Match, MutableMapping, MutableSequence, MutableSet, NamedTuple, Never, NewType,
    NoDefault, NoExtraItems, NoReturn, NotRequired, Optional, OrderedDict, ParamSpec, Pattern,
    Protocol, ReadOnly, Required, Reversible, Self, Sequence, Set, Sized, SupportsAbs,
    SupportsBytes, SupportsComplex, SupportsFloat, SupportsIndex, SupportsInt, SupportsRound,
    TYPE_CHECKING, Text, TextIO, Tuple, Type, TypeAlias, TypeGuard, TypeIs, TypeVar, TypeVarTuple,
    TypedDict, Union, Unpack, ValuesView, assert_never, assert_type, cast, dataclass_transform,
    disjoint_base, final, no_type_check, overload, override, reveal_type, runtime_checkable,
)
from typing import runtime_checkable as runtime
from warnings import deprecated
