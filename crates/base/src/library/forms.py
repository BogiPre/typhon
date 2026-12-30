# Types as values: `list[int]`, `int | None`, and what `typing` has beside the classes.
from builtins.values import _HeldClass, _is_below_any
from builtins.typing import NoDefault
from typing import Any, Callable, Iterator, Never, cast, final

def RefuseLater(allowed: bool, text: str) -> None: ...

# How a type looks inside of another one. The class of `None` has two names: this one in types that
# Python has built in, and its own one in those of `typing`.
def _type_text(value: Any, none: str = "None") -> str:
    if value is _NoneType:
        return none
    if isinstance(value, _HeldClass):
        own = value.__qualname__
        return own if value.__module__ == "builtins" else f"{value.__module__}.{own}"
    if isinstance(value, TypeAliasType):
        return f"{value.__module__}.{value.__name__}"
    if value is ...:
        return "..."
    if isinstance(value, (list, tuple)):
        return f"[{_type_texts(_parts_of(value), none)}]"
    RefuseLater(not callable(value) or _is_form(value), "a function inside of a type is not supported yet")
    return repr(value)

def _type_texts(all: tuple[Any, ...], none: str = "None") -> str:
    return ", ".join([_type_text(part, none) for part in all])

def _hash_of(all: tuple[Any, ...]) -> int:
    return hash(tuple([_hash_one(part) for part in all]))

# Two that are equal have the same one, but others can too.
def _hash_one(part: Any) -> int:
    if isinstance(part, _HeldClass):
        return part._number
    if isinstance(part, (GenericAlias, _GenericAlias, Union, ForwardRef)):
        return hash(part)
    if isinstance(part, (int, str, bytes)):
        return hash(part)
    if isinstance(part, tuple):
        return _hash_of(cast("tuple[Any, ...]", part))
    if isinstance(part, (list, dict, set)):
        raise TypeError(f"unhashable type: '{type(part).__name__}'")
    return 0

_NoneType: Any = type(None)

def _is_form(value: Any) -> bool:
    if isinstance(value, (GenericAlias, _GenericAlias, Union, _Special, TypeAliasType, ForwardRef)):
        return True
    return isinstance(value, (_TypeParam, ParamSpecArgs, ParamSpecKwargs))

# What stands between the brackets: several types, or only one.
def _parts_of(index: Any) -> tuple[Any, ...]:
    if isinstance(index, list):
        return tuple(cast("list[Any]", index))
    if isinstance(index, tuple):
        return cast("tuple[Any, ...]", index)
    return (index,)

def _between(index: Any) -> tuple[Any, ...]:
    return cast("tuple[Any, ...]", index) if isinstance(index, tuple) else (index,)

# `typing` takes `None` for its class, and a text for a type with this name.
def _as_type(value: Any) -> Any:
    if value is None:
        return _NoneType
    if isinstance(value, str):
        return ForwardRef(value)
    return value

def _cut(text: str) -> str:
    return text[:100]

# The type variables of some types, each of them once.
def _params_in(all: tuple[Any, ...]) -> tuple[Any, ...]:
    found: list[Any] = []
    for part in all:
        for param in _params_of(part):
            if not any([param is known for known in found]):
                found.append(param)
    return tuple(found)

def _params_of(part: Any) -> tuple[Any, ...]:
    if isinstance(part, _TypeParam):
        return (part,)
    if isinstance(part, (GenericAlias, _GenericAlias, Union)):
        return part.__parameters__
    if isinstance(part, (list, tuple)):
        return _params_in(_parts_of(part))
    return ()

# `alias[int]`, where the alias still has type variables.
def _filled(alias: Any, index: Any) -> Any:
    params = _params_of(alias)
    if not params:
        raise TypeError(f"{alias!r} is not a generic class")
    is_plain = all([isinstance(param, TypeVar) for param in params])
    RefuseLater(is_plain, "types for a `ParamSpec` or a `TypeVarTuple` of a type that is a value are not supported yet")
    is_own = not isinstance(alias, GenericAlias)
    given = tuple([_as_type(part) if is_own else part for part in _between(index)])
    if len(given) != len(params):
        many = "many" if len(given) > len(params) else "few"
        count = f"{len(params)}" if len(given) > len(params) else f"at least {len(params)}"
        raise TypeError(f"Too {many} arguments for {alias!r}; actual {len(given)}, expected {count}")
    return _with(alias, params, given)

def _with(part: Any, params: tuple[Any, ...], given: tuple[Any, ...]) -> Any:
    if isinstance(part, TypeVar):
        for place, param in enumerate(params):
            if param is part:
                return given[place]
        return part
    if not _params_of(part):
        return part
    if isinstance(part, GenericAlias):
        return GenericAlias(part.__origin__, tuple([_with(arg, params, given) for arg in part.__args__]))
    if isinstance(part, _GenericAlias):
        return part._like(tuple([_with(arg, params, given) for arg in part.__args__]))
    if isinstance(part, Union):
        return _union_of(tuple([_with(arg, params, given) for arg in part.__args__]))
    if isinstance(part, list):
        return [_with(arg, params, given) for arg in cast("list[Any]", part)]
    return tuple([_with(arg, params, given) for arg in _parts_of(part)])

def _name_in(origin: Any) -> Any:
    if isinstance(origin, (_HeldClass, TypeAliasType)):
        return origin.__name__
    RefuseLater(False, "the name of this type is not supported yet")
    return None

# Whether this is the `Callable` of `collections.abc`, which puts the types that it takes in brackets.
def _is_callable(origin: Any) -> bool:
    return isinstance(origin, _HeldClass) and origin.__name__ == "Callable" and origin.__module__ == "collections.abc"

# `list[int]`, and any other class of Python with types.
@final
class GenericAlias:
    def __init__(self, origin: Any, args: Any, /) -> None:
        self.__origin__ = origin
        self.__args__: tuple[Any, ...] = _between(args)
        self.__unpacked__ = False

    @property
    def __parameters__(self) -> tuple[Any, ...]:
        return _params_in(self.__args__)

    @property
    def __name__(self) -> Any:
        return _name_in(self.__origin__)

    @property
    def __value__(self) -> Any:
        if isinstance(self.__origin__, TypeAliasType):
            return self.__origin__.__value__
        raise AttributeError(f"type object {_name_in(self.__origin__)!r} has no attribute '__value__'")

    def __repr__(self) -> str:
        if _is_callable(self.__origin__) and not _is_open(self.__args__):
            return f"collections.abc.Callable[{_callable_texts(self.__args__)}]"
        return f"{_type_text(self.__origin__)}[{_type_texts(self.__args__) or '()'}]"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, GenericAlias):
            return NotImplemented
        return self.__origin__ == other.__origin__ and self.__args__ == other.__args__

    def __hash__(self) -> int:
        return _hash_one(self.__origin__) ^ _hash_of(self.__args__)

    def __getitem__(self, index: Any) -> Any:
        return _filled(self, index)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

# `List[int]`, and `Box[int]` for a class of the program, which has no name here.
class _GenericAlias:
    def __init__(self, origin: Any, args: tuple[Any, ...], name: str = "") -> None:
        self.__origin__ = origin
        self.__args__ = args
        self._name = name

    @property
    def __parameters__(self) -> tuple[Any, ...]:
        return _params_in(self.__args__)

    @property
    def __name__(self) -> Any:
        return self._name or _name_in(self.__origin__)

    def _like(self, args: tuple[Any, ...]) -> _GenericAlias:
        return _GenericAlias(self.__origin__, args, self._name)

    def _text(self) -> str:
        return f"typing.{self._name}" if self._name else _type_text(self.__origin__)

    def __repr__(self) -> str:
        return f"{self._text()}[{_type_texts(self.__args__, "NoneType") or '()'}]"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, _GenericAlias):
            return NotImplemented
        return self._is_same(other)

    def _is_same(self, other: _GenericAlias) -> bool:
        return self.__origin__ == other.__origin__ and self.__args__ == other.__args__

    def __hash__(self) -> int:
        return _hash_one(self.__origin__) ^ _hash_of(self.__args__)

    def __getitem__(self, index: Any) -> Any:
        return _filled(self, index)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

@final
class _CallableGenericAlias(_GenericAlias):
    def _like(self, args: tuple[Any, ...]) -> _GenericAlias:
        return _CallableGenericAlias(self.__origin__, args, self._name)

    def __repr__(self) -> str:
        return f"typing.Callable[{_callable_texts(self.__args__)}]"

def _callable_texts(args: tuple[Any, ...]) -> str:
    if _is_open(args):
        return _type_texts(args, "NoneType")
    return f"[{_type_texts(args[:-1], "NoneType")}], {_type_text(args[-1], "NoneType")}"

# Whether these are the types of a `Callable` that takes anything, or what a `ParamSpec` says.
def _is_open(args: tuple[Any, ...]) -> bool:
    if len(args) != 2:
        return False
    first = args[0]
    is_joined = isinstance(first, _GenericAlias) and first._name == "Concatenate"
    return first is ... or isinstance(first, ParamSpec) or is_joined

@final
class _LiteralGenericAlias(_GenericAlias):
    def __repr__(self) -> str:
        return f"typing.Literal[{', '.join([repr(part) for part in self.__args__])}]"

    # `Literal[1]` isn't `Literal[True]`.
    def _is_same(self, other: _GenericAlias) -> bool:
        if not isinstance(other, _LiteralGenericAlias):
            return False
        one, two = self.__args__, other.__args__
        return all([_has_value(two, part) for part in one]) and all([_has_value(one, part) for part in two])

    def __hash__(self) -> int:
        return sum([_hash_one(part) for part in self.__args__])

def _has_value(all: tuple[Any, ...], value: Any) -> bool:
    return any([_is_like(part, value) for part in all])

# Whether two values are the same, and also have the same class.
def _is_like(one: Any, two: Any) -> bool:
    if isinstance(one, _HeldClass) or isinstance(two, _HeldClass):
        return one is two
    return type(one) is type(two) and one == two

@final
class _AnnotatedAlias(_GenericAlias):
    def __init__(self, origin: Any, metadata: tuple[Any, ...]) -> None:
        super().__init__(origin, (origin,), "Annotated")
        self.__metadata__ = metadata

    def _like(self, args: tuple[Any, ...]) -> _GenericAlias:
        return _AnnotatedAlias(args[0], self.__metadata__)

    def __repr__(self) -> str:
        others = ", ".join([repr(part) for part in self.__metadata__])
        return f"typing.Annotated[{_type_text(self.__origin__, "NoneType")}, {others}]"

    def _is_same(self, other: _GenericAlias) -> bool:
        if not isinstance(other, _AnnotatedAlias):
            return False
        return self.__origin__ == other.__origin__ and self.__metadata__ == other.__metadata__

    def __hash__(self) -> int:
        return _hash_one(self.__origin__) ^ _hash_of(self.__metadata__)

# `int | None`
@final
class Union:
    def __init__(self, args: tuple[Any, ...]) -> None:
        self.__args__ = args

    @property
    def __parameters__(self) -> tuple[Any, ...]:
        return _params_in(self.__args__)

    @property
    def __origin__(self) -> Any:
        return Union

    @property
    def __name__(self) -> str:
        return "Union"

    def __repr__(self) -> str:
        return " | ".join([_type_text(part) for part in self.__args__])

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, Union):
            return NotImplemented
        is_long = len(self.__args__) == len(other.__args__)
        return is_long and all([part in other.__args__ for part in self.__args__])

    def __hash__(self) -> int:
        return sum([_hash_one(part) for part in self.__args__])

    def __getitem__(self, index: Any) -> Any:
        return _filled(self, index)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

# `Union[...]` with these: each type once, and those of a union by themselves.
def _union_of(all: tuple[Any, ...]) -> Any:
    found: list[Any] = []
    for part in all:
        inner = part.__args__ if isinstance(part, Union) else (_as_type(part),)
        found.extend([one for one in inner if one not in found])
    return found[0] if len(found) == 1 else Union(tuple(found))

# `left | right`
def _either(left: Any, right: Any) -> Union:
    for side in (left, right):
        if not (side is None or isinstance(side, _HeldClass) or _is_form(side)):
            RefuseLater(False, "`|` with this value and a type is not supported yet")
    found = _union_of((left, right))
    RefuseLater(isinstance(found, Union), "`|` with the same type on both sides is not supported yet")
    return cast("Union", found)

# What `typing` has under a name. It is one object for each name.
class _Special:
    def __init__(self, name: str, origin: Any, count: int) -> None:
        self._name = name
        self.__origin__ = origin
        # How many types it takes, if it is a class.
        self._count = count
        self._known: list[tuple[Any, Any]] = []

    def __repr__(self) -> str:
        return f"typing.{self._name}"

    def __getitem__(self, index: Any) -> Any:
        return _special_item(self, index)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

@final
class _SpecialForm(_Special): ...

@final
class _TypedCacheSpecialForm(_Special): ...

@final
class _TypeFormForm(_Special): ...

@final
class _AnyMeta(_Special): ...

@final
class _SpecialGenericAlias(_Special): ...

@final
class _CallableType(_Special): ...

@final
class _TupleType(_Special): ...

_specials: dict[str, _Special] = {}

def _special(name: str, origin: Any = None, count: int = 1) -> _Special:
    if name not in _specials:
        _specials[name] = _new_special(name, origin, count)
    return _specials[name]

def _new_special(name: str, origin: Any, count: int) -> _Special:
    match name:
        case "Any":
            return _AnyMeta(name, origin, count)
        case "Literal":
            return _TypedCacheSpecialForm(name, origin, count)
        case "TypeForm":
            return _TypeFormForm(name, origin, count)
        case "Callable":
            return _CallableType(name, origin, count)
        case "Tuple":
            return _TupleType(name, origin, count)
        case _ if origin is None:
            return _SpecialForm(name, origin, count)
        case _:
            return _SpecialGenericAlias(name, origin, count)

# What the last of them are if nobody says it.
def _defaults_of(name: str) -> tuple[Any, ...]:
    match name:
        case "Generator":
            return (_NoneType, _NoneType)
        case "AsyncGenerator":
            return (_NoneType,)
        case "ContextManager":
            return (Union((bool, _NoneType)),)
        case _:
            return ()

# Python gives the same object to whoever asks for the same types again.
def _special_item(special: _Special, index: Any) -> Any:
    for known in special._known:
        if _is_same_index(known[0], index):
            return known[1]
    found = _new_item(special, index)
    special._known.append((index, found))
    return found

def _is_same_index(one: Any, two: Any) -> bool:
    if isinstance(one, tuple) and isinstance(two, tuple):
        first, second = _between(one), _between(two)
        return len(first) == len(second) and all([_is_same_index(first[at], second[at]) for at in range(len(first))])
    return _is_like(one, two)

def _new_item(special: _Special, index: Any) -> Any:
    name, parts = special._name, _between(index)
    match name:
        case "Optional":
            if isinstance(index, tuple):
                raise TypeError(f"typing.Optional requires a single type. Got {_cut(repr(index))}.")
            return _union_of((index, None))
        case "Union":
            return _union_of(parts)
        case "Literal":
            return _literal_of(parts)
        case "Annotated":
            return _annotated_of(parts)
        case "Callable":
            return _callable_of(special.__origin__, parts)
        case "Tuple":
            return _GenericAlias(special.__origin__, tuple([_as_type(part) for part in parts]), name)
        case "Generic":
            return _GenericAlias(Generic, _variables_of(name, parts), name)
        case "Protocol":
            return _GenericAlias(Protocol, _variables_of(name, parts), name)
        case "Concatenate":
            if not parts:
                raise TypeError("Cannot take a Concatenate of no types.")
            if parts[-1] is not ... and not isinstance(parts[-1], ParamSpec):
                raise TypeError("The last parameter to Concatenate should be a ParamSpec variable or ellipsis.")
            return _GenericAlias(special, tuple([_as_type(part) for part in parts]), name)
        case "Any":
            raise TypeError("type 'Any' is not subscriptable")
        case "Self" | "Never" | "NoReturn" | "LiteralString" | "TypeAlias":
            raise TypeError(f"typing.{name} is not subscriptable")
        case _:
            pass
    if special.__origin__ is not None:
        return _with_count(special, tuple([_as_type(part) for part in parts]))
    if isinstance(index, tuple):
        is_newer = name in ("Required", "NotRequired", "ReadOnly")
        wrong = f"{name} accepts only a single type" if is_newer else f"typing.{name} accepts only single type"
        raise TypeError(f"{wrong}. Got {_cut(repr(index))}.")
    return _GenericAlias(special, (_as_type(index),), name)

# What is in the brackets of `Generic` or `Protocol`.
def _variables_of(name: str, parts: tuple[Any, ...]) -> tuple[Any, ...]:
    given = tuple([_as_type(part) for part in parts])
    if not given:
        raise TypeError(f"Parameter list to {name}[...] cannot be empty")
    if not all([_is_variable(part) for part in given]):
        kinds = "type variables or parameter specification variables"
        raise TypeError(f"Parameters to {name}[...] must all be {kinds}.")
    if any([part in given[:at] for at, part in enumerate(given)]):
        raise TypeError(f"Parameters to {name}[...] must all be unique")
    return given

def _is_variable(part: Any) -> bool:
    if isinstance(part, _GenericAlias) and part._name == "Unpack":
        return isinstance(part.__args__[0], TypeVarTuple)
    return isinstance(part, (TypeVar, ParamSpec))

def _with_count(special: _Special, given: tuple[Any, ...]) -> Any:
    name, count, defaults = special._name, special._count, _defaults_of(special._name)
    if count == 0:
        raise TypeError(f"typing.{name} is not a generic class")
    missing = count - len(given)
    if not 0 <= missing <= len(defaults):
        many = "many" if missing < 0 else "few"
        expected = f"at least {count - len(defaults)}" if defaults else f"{count}"
        raise TypeError(f"Too {many} arguments for typing.{name}; actual {len(given)}, expected {expected}")
    return _GenericAlias(special.__origin__, given + defaults[len(defaults) - missing:], name)

def _literal_of(all: tuple[Any, ...]) -> Any:
    found: list[Any] = []
    for part in all:
        inner = part.__args__ if isinstance(part, _LiteralGenericAlias) else (part,)
        for one in inner:
            if not _has_value(tuple(found), one):
                found.append(one)
    return _LiteralGenericAlias(_special("Literal"), tuple(found), "Literal")

def _annotated_of(parts: tuple[Any, ...]) -> Any:
    if len(parts) < 2:
        raise TypeError("Annotated[...] should be used with at least two arguments (a type and an annotation).")
    origin = _as_type(parts[0])
    if isinstance(origin, _AnnotatedAlias):
        return _AnnotatedAlias(origin.__origin__, origin.__metadata__ + parts[1:])
    return _AnnotatedAlias(origin, parts[1:])

def _callable_of(origin: Any, parts: tuple[Any, ...]) -> Any:
    if len(parts) != 2:
        raise TypeError("Callable must be used as Callable[[arg, ...], result].")
    return _CallableGenericAlias(origin, tuple([_as_type(part) for part in _flat(parts)]), "Callable")

# The types of `Callable[[int, str], bool]` in one row.
def _flat(parts: tuple[Any, ...]) -> tuple[Any, ...]:
    takes, gives = parts[0], parts[1]
    return (*_parts_of(takes), gives) if isinstance(takes, (list, tuple)) else (takes, gives)

# `kind[index]` for a class of Python, for its `Callable`, and for a class of the program.
def _class_item(kind: Any, index: Any) -> GenericAlias:
    return GenericAlias(kind, index)

def _callable_item(kind: Any, index: Any) -> GenericAlias:
    parts = _between(index)
    if len(parts) != 2:
        raise TypeError("Callable must be used as Callable[[arg, ...], result].")
    if not isinstance(parts[0], (list, tuple)) and not _is_open(parts):
        raise TypeError(f"Expected a list of types, an ellipsis, ParamSpec, or Concatenate. Got {parts[0]}")
    return GenericAlias(kind, _flat(parts))

def _own_item(kind: Any, index: Any) -> _GenericAlias:
    return _GenericAlias(kind, tuple([_as_type(part) for part in _between(index)]))

# What stands for a type that only comes with the use, and what is like it.
class _TypeParam:
    def __init__(self, name: str, bound: Any, constraints: tuple[Any, ...], default: Any, sign: str) -> None:
        self.__name__ = name
        self.__bound__: Any = None if bound is None else _as_type(bound)
        self.__constraints__ = tuple([_as_type(part) for part in constraints])
        self.__default__ = default
        self._sign = sign

    def has_default(self) -> bool:
        return self.__default__ is not NoDefault

    @property
    def __covariant__(self) -> bool:
        return self._sign == "+"

    @property
    def __contravariant__(self) -> bool:
        return self._sign == "-"

    @property
    def __infer_variance__(self) -> bool:
        return self._sign == ""

    def __repr__(self) -> str:
        return self._sign + self.__name__

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

@final
class TypeVar(_TypeParam): ...

@final
class ParamSpec(_TypeParam):
    @property
    def args(self) -> ParamSpecArgs:
        return ParamSpecArgs(self)

    @property
    def kwargs(self) -> ParamSpecKwargs:
        return ParamSpecKwargs(self)

@final
class TypeVarTuple(_TypeParam): ...

_AnyStr: list[TypeVar] = []

def _any_str() -> TypeVar:
    if not _AnyStr:
        _AnyStr.append(TypeVar("AnyStr", None, (bytes, str), NoDefault, "~"))
    return _AnyStr[0]

# The classes that only say something about those below them.
@final
class Generic: ...

@final
class Protocol: ...

@final
class ParamSpecArgs:
    def __init__(self, origin: ParamSpec) -> None:
        self.__origin__ = origin

    def __repr__(self) -> str:
        return f"{self.__origin__.__name__}.args"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, ParamSpecArgs):
            return NotImplemented
        return self.__origin__ is other.__origin__

    def __hash__(self) -> int:
        return hash(self.__origin__.__name__)

@final
class ParamSpecKwargs:
    def __init__(self, origin: ParamSpec) -> None:
        self.__origin__ = origin

    def __repr__(self) -> str:
        return f"{self.__origin__.__name__}.kwargs"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, ParamSpecKwargs):
            return NotImplemented
        return self.__origin__ is other.__origin__

    def __hash__(self) -> int:
        return hash(self.__origin__.__name__)

# `type Name = ...`, which computes its value when somebody asks for it.
@final
class TypeAliasType:
    def __init__(self, name: str, value: Callable[[], Any], params: tuple[Any, ...], module: str) -> None:
        self.__name__ = name
        self.__module__ = module
        self._value = value
        self.__type_params__ = params

    @property
    def __value__(self) -> Any:
        return self._value()

    def __repr__(self) -> str:
        return self.__name__

    def __getitem__(self, index: Any) -> Any:
        if not self.__type_params__:
            raise TypeError("Only generic type aliases are subscriptable")
        return GenericAlias(self, index)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

# Those of the program, by the place of the statement.
_aliases: dict[int, TypeAliasType] = {}

def _new_alias(at: int, name: str, value: Callable[[], Any], params: tuple[Any, ...], module: str) -> None:
    _aliases[at] = TypeAliasType(name, value, params, module)

def _alias_at(at: int, name: str) -> TypeAliasType:
    if at not in _aliases:
        raise NameError(f"name '{name}' is not defined")
    return _aliases[at]

# A type that is only a text so far.
@final
class ForwardRef:
    __module__ = "annotationlib"

    def __init__(self, arg: str, *, module: str | None = None) -> None:
        self.__forward_arg__ = arg
        self.__forward_module__ = module

    def __repr__(self) -> str:
        module = "" if self.__forward_module__ is None else f", module={self.__forward_module__!r}"
        return f"ForwardRef({self.__forward_arg__!r}{module})"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, ForwardRef):
            return NotImplemented
        return self.__forward_arg__ == other.__forward_arg__ and self.__forward_module__ == other.__forward_module__

    def __hash__(self) -> int:
        return hash(self.__forward_arg__)

    def __or__(self, other: Any) -> Union:
        return _either(self, other)

    def __ror__(self, other: Any) -> Union:
        return _either(other, self)

def get_origin(tp: Any, /) -> Any:
    if isinstance(tp, _AnnotatedAlias):
        return _special("Annotated")
    if isinstance(tp, (GenericAlias, _GenericAlias, _Special, ParamSpecArgs, ParamSpecKwargs)):
        return tp.__origin__
    return Union if isinstance(tp, Union) else None

def get_args(tp: Any, /) -> tuple[Any, ...]:
    if isinstance(tp, _AnnotatedAlias):
        return (tp.__origin__, *tp.__metadata__)
    if isinstance(tp, (GenericAlias, _CallableGenericAlias)):
        args = tp.__args__
        if (isinstance(tp, _GenericAlias) or _is_callable(tp.__origin__)) and not _is_open(args):
            return (list(args[:-1]), args[-1])
        return args
    if isinstance(tp, (_GenericAlias, Union)):
        return tp.__args__
    return ()

# `isinstance` and `issubclass` with a type that only the running program knows.
def _is_below_form(one: _HeldClass, kind: Any, problem: str) -> bool:
    if isinstance(kind, (Union, tuple)):
        # What comes after the right one doesn't matter.
        for part in kind.__args__ if isinstance(kind, Union) else _between(kind):
            if _is_below_form(one, part, problem):
                return True
        return False
    if isinstance(kind, GenericAlias):
        raise TypeError(f"{problem} argument 2 cannot be a parameterized generic")
    if isinstance(kind, _GenericAlias):
        raise TypeError("Subscripted generics cannot be used with class and instance checks")
    RefuseLater(not _is_form(kind), "asking for this type is not supported yet")
    end = "a type, a tuple of types, or a union" if problem == "isinstance()" else "a class, a tuple of classes, or a union"
    return _is_below_any(one, kind, f"{problem} arg 2 must be {end}")

def _is_instance_of_form[T](value: T, kind: Any) -> bool:
    return _is_below_form(type(value), kind, "isinstance()")

def _is_subclass_of_form(one: Any, kind: Any) -> bool:
    if not isinstance(one, _HeldClass):
        raise TypeError("issubclass() arg 1 must be a class")
    return _is_below_form(one, kind, "issubclass()")
