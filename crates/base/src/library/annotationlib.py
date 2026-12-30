# Annotations as values. The compiler notes those of each class and function of a program that asks
# for them, by the place where it starts.
from builtins.forms import ForwardRef, GenericAlias, Union, _as_type, _union_of
from builtins.forms import _AnnotatedAlias, _GenericAlias, _LiteralGenericAlias
from builtins.values import _HeldClass, _places
from enum import IntEnum
from typing import Any, Callable

def RefuseLater(allowed: bool, text: str) -> None: ...

class Format(IntEnum):
    VALUE = 1
    VALUE_WITH_FAKE_GLOBALS = 2
    FORWARDREF = 3
    STRING = 4

type _Table = dict[str, Any]

class _Noted:
    def __init__(
        self, kind: str, module: str, above: tuple[str, ...], texts: dict[str, str], raw: Callable[[], _Table],
        read: Callable[[], _Table] | None, whole: Callable[[], _Table] | None,
    ) -> None:
        self._kind = kind
        self._module = module
        # The places of the classes above it, in the order in which their annotations come.
        self._above = above
        # The annotations as they are written, as they are with a text for each type in quotes, with
        # the types of those that are only a text, and with all types. The last two are only there if
        # they are something else.
        self._texts = texts
        self._raw = raw
        self._read = read
        self._whole = whole
        self._table: _Table | None = None

    # What `__annotations__` gives each time.
    def _values(self) -> _Table:
        if self._table is None:
            self._table = self._new()
        return self._table

    def _new(self) -> _Table:
        values = self._raw()
        match self._kind:
            case "tuple":
                return {name: _as_type(value) for name, value in values.items()}
            case "dict":
                all: _Table = {}
                for noted in [*[_noted_at(place) for place in self._above], self]:
                    module = noted._module
                    for name, value in noted._raw().items():
                        all[name] = ForwardRef(value, module=module) if isinstance(value, str) else _as_type(value)
                return all
            case _:
                return values

    def _check_same(self) -> None:
        is_same = self._table is None or self._table == self._new()
        RefuseLater(is_same, "asking for annotations after a change of `__annotations__` is not supported yet")

_noted: dict[str, _Noted] = {}

def _note(
    place: str, kind: str, module: str, above: tuple[str, ...], texts: dict[str, str], raw: Callable[[], _Table],
    read: Callable[[], _Table] | None, whole: Callable[[], _Table] | None,
) -> None:
    _noted[place] = _Noted(kind, module, above, texts, raw, read, whole)

# The classes that are there by now, and the same by their modules and names.
_defined: set[str] = set()
_classes: dict[tuple[str, str], Any] = {}

def _note_class(kind: Any, place: str) -> None:
    _defined.add(place)
    if isinstance(kind, _HeldClass):
        _places[kind._number] = place
        _classes[kind.__module__, kind.__qualname__] = kind

# What a type in quotes means that isn't written in an annotation itself, but in an alias. Python
# looks for it in the module of the annotation.
def _class_in(module: str, text: str) -> Any:
    found = _classes.get((module, text))
    RefuseLater(found is not None, "this type in quotes outside of an annotation is not supported yet")
    return found

# These annotations need the class with this name and place.
def _checked(table: _Table, name: str, place: str) -> _Table:
    if place not in _defined:
        raise NameError(f"name '{name}' is not defined")
    return table

# The compiler gives the place of a class or a function. `-` and a text mean that Python says this
# about the missing `__annotations__`, `=` is an object of `lru_cache` around the function at that
# place, and a `lambda` has an empty one.
def _noted_at(place: str) -> _Noted:
    place = place.removeprefix("=")
    RefuseLater(place in _noted, "the annotations of this are not supported yet")
    return _noted[place]

def _is_empty(place: str) -> bool:
    return place in ("", "=") or place.startswith("-")

def _annotations_at(place: str) -> _Table:
    if place == "":
        return {}
    if place.startswith("="):
        raise AttributeError("'functools._lru_cache_wrapper' object has no attribute '__annotations__'")
    if place.startswith("-"):
        raise AttributeError(place[1:])
    return _noted_at(place)._values()

def _has_annotations(place: str) -> bool:
    return not place.startswith(("-", "="))

def _annotations_or(place: str, default: Any) -> Any:
    return _annotations_at(place) if _has_annotations(place) else default

# `get_annotations(object, eval_str=..., format=...)`
def _get_annotations(place: str, eval_str: bool, format: Format | int) -> _Table:
    if format == Format.VALUE_WITH_FAKE_GLOBALS:
        raise ValueError("The VALUE_WITH_FAKE_GLOBALS format is for internal use only")
    if eval_str and format != Format.VALUE:
        raise ValueError("eval_str=True is only supported with format=Format.VALUE")
    if _is_empty(place):
        return {}
    noted = _noted_at(place)
    if format == Format.FORWARDREF:
        try:
            return dict(noted._values())
        except NameError:
            RefuseLater(False, "the annotation of a name that isn't defined yet is not supported yet")
    if not eval_str and format != Format.STRING:
        return dict(noted._values())
    noted._check_same()
    RefuseLater(noted._kind == "", "this for a `NamedTuple` or a `TypedDict` is not supported yet")
    if not eval_str:
        RefuseLater("" not in noted._texts.values(), "one of these annotations as a text is not supported yet")
        return {name: text for name, text in noted._texts.items()}
    raw = noted._raw()
    values = raw if noted._read is None else noted._read()
    for name, value in values.items():
        # Python reads a text once, wherever it comes from.
        if isinstance(value, str) and raw.get(name) == value:
            values[name] = _class_in(noted._module, value)
    return values

def _hints_at(place: str, include_extras: bool) -> _Table:
    if _is_empty(place):
        return {}
    hints: _Table = {}
    for noted in [_noted_at(above) for above in (*_noted_at(place)._above, place)]:
        noted._check_same()
        for name, value in (noted._whole or noted._raw)().items():
            value = _without_quotes(_as_type(value), noted._module)
            hints[name] = value if include_extras else _without_extras(value)
    return hints

def _without_quotes(form: Any, module: str) -> Any:
    if isinstance(form, ForwardRef):
        return _class_in(module, form.__forward_arg__)
    if isinstance(form, _LiteralGenericAlias) or not isinstance(form, (GenericAlias, _GenericAlias, Union)):
        return form
    is_plain = isinstance(form, GenericAlias)
    all = [_as_type(arg) if is_plain and isinstance(arg, str) else arg for arg in form.__args__]
    return _with_args(form, tuple([_without_quotes(arg, module) for arg in all]))

def _without_extras(form: Any) -> Any:
    if isinstance(form, _AnnotatedAlias):
        return _without_extras(form.__origin__)
    if isinstance(form, _GenericAlias) and form._name in ("Required", "NotRequired", "ReadOnly"):
        return _without_extras(form.__args__[0])
    if not isinstance(form, (GenericAlias, _GenericAlias, Union)):
        return form
    return _with_args(form, tuple([_without_extras(arg) for arg in form.__args__]))

def _with_args(form: GenericAlias | _GenericAlias | Union, args: tuple[Any, ...]) -> Any:
    if args == form.__args__:
        return form
    if isinstance(form, GenericAlias):
        return GenericAlias(form.__origin__, args)
    return _union_of(args) if isinstance(form, Union) else form._like(args)
