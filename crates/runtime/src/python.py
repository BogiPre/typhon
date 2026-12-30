# The half of a module of compiled code that is easier to say in Python. `python.rs` runs it once, and
# what the compiler wrote behind it: `exports`, `types` and `modules`. Both share these names.
import atexit
import builtins
import sys
from _collections_abc import MutableMapping, MutableSequence, MutableSet
from functools import partial
from os.path import dirname, join
from types import FunctionType, ModuleType, TracebackType


def refuse_class(cls, is_inside=False, **options):
    if not is_inside:
        raise TypeError(f"type {cls.__base__.__name__!r} is not an acceptable base type, because it is compiled")


def refuse_copy(self):
    raise TypeError(f"cannot pickle {type(self).__name__!r} object")


setattr(Object, "__init_subclass__", classmethod(refuse_class))
setattr(Object, "__reduce__", refuse_copy)
freeze(Object)


# Calls

def bind(number):
    """A function that sorts arguments for an export, and says what is wrong with them like Python."""
    _, name, params, args, *_ = exports[number]
    names = {}
    exec(f"def bind({params}): return ({''.join(arg + ', ' for arg in args)})", names)
    function = names["bind"]
    function.__name__ = function.__qualname__ = name
    return function


def write(text):
    """Prints a text, where halves of pairs stand for bytes that aren't text."""
    if sys.stdout is None:
        return
    try:
        sys.stdout.write(text)
    except UnicodeEncodeError:
        if not any("\udc80" <= letter <= "\udcff" for letter in text):
            raise
        sys.stdout.flush()
        sys.stdout.buffer.write(text.encode(errors="surrogateescape"))


def arguments():
    return [str(one).encode(errors="surrogateescape") for one in getattr(sys, "argv", [])] or [b""]


def name_of(value):
    return "None" if value is None else type(value).__name__


def fail(number, place, value, wrong, parts):
    """The exception for one of compiled code, or for an argument with a wrong type."""
    parts = iter(parts)
    if place < 0:
        return told(parts)
    shown, _, _, args, wanted, has_one, foreign = exports[number]
    what = f"{shown}() argument {args[place]!r}" if has_one else shown
    if next(parts) == 0:
        return TypeError(f"compiled code keeps {what}, which other code can change too, so it needs a copy")
    if next(parts) == "OverflowError":
        return OverflowError(f"{what} has an int that is too large for 64 bits")
    if foreign is not None:
        return foreign
    if wrong is value:
        return TypeError(f"{what} must be {wanted[place]}, not {name_of(wrong)}")
    return TypeError(f"{what} must be {wanted[place]}, but there is {name_of(wrong)} in it")


def told(parts):
    last, was_cause = None, False
    for _ in range(next(parts)):
        kind, message, args, notes, address, is_cause = [next(parts) for _ in range(6)]
        places = [next(parts) for _ in range(next(parts))]
        inner = [told(parts) for _ in range(next(parts))]
        error = make_error(kind, message, args, address, inner)
        for note in notes.splitlines():
            error.add_note(note)
        trace = None
        for place in places:
            trace = trace_through(trace, place)
        error.__traceback__ = trace
        if was_cause:
            error.__cause__ = last
        error.__context__, last, was_cause = last, error, is_cause
    return last


def make_error(kind, message, args, address, inner):
    module, _, name = kind.rpartition(".")
    number = errors.get(kind)
    if number is not None:
        made = value_class(number)
    else:
        made = getattr(__import__(module or "builtins", fromlist=[name]), name)
    if inner:
        error = made(message.rpartition(" (")[0], inner)
    else:
        from ast import literal_eval
        try:
            args = (message,) if args is None else literal_eval(f"({args},)") if args else ()
        except ValueError:
            # Something in there has no text that Python can read back.
            args = (message,)
        if made.__init__ is OSError.__init__ and len(args) == 2:
            args += paths_in(message[len(f"[Errno {args[0]}] {args[1]}: "):])
        error = made.__new__(made, *args)
        error.args = args[:2] if issubclass(made, OSError) else args
        if not isinstance(made.__init__, FunctionType):
            error.__init__(*args)
    for name, value in describe(address).items() if address else ():
        setattr(error, name, value)
    return error


def paths_in(text):
    """The paths at the end of the text of an `OSError`, as further arguments for a new one."""
    from ast import literal_eval
    if not text:
        return ()
    first, arrow, second = text.partition(" -> ")
    return (literal_eval(first), None, literal_eval(second)) if arrow else (literal_eval(text),)


def trace_through(trace, place):
    """One more entry of a traceback, for lines like `  File "a.py", line 3, in area`."""
    head = place.split("\n", 1)[0]
    path, _, rest = head[8:].rpartition('", line ')
    line, _, name = rest.partition(", in ")
    if path == "<python>":
        return trace
    # A frame has to run once.
    code = raise_nothing.__code__.replace(co_filename=folder + path, co_name=name, co_qualname=name)
    try:
        FunctionType(code, {})()
    except ZeroDivisionError as error:
        frame = error.__traceback__.tb_next.tb_frame
    return TracebackType(trace, frame, -1, int(line))


def raise_nothing():
    1 / 0


# What other objects of Python stand for

class List(Object, MutableSequence, is_inside=True):
    """A list that belongs to compiled code. Every change is one of that list."""

    __slots__ = ()
    __hash__ = None
    _like = list

    def _range(self, index):
        return range(*index.indices(len(self)))

    def __getitem__(self, index):
        if isinstance(index, slice):
            return self._like([self._get(at) for at in self._range(index)])
        return self._get(index)

    def __setitem__(self, index, value):
        if isinstance(index, slice):
            items = self._like(self)
            items[index] = value
            self._fill(items)
        else:
            self._set(index, value)

    def __delitem__(self, index):
        if isinstance(index, slice):
            for at in sorted(self._range(index), reverse=True):
                self._delete(at)
        else:
            self._delete(index)

    def copy(self):
        return self._like(self)

    def sort(self, *, key=None, reverse=False):
        self._fill(sorted(self, key=key, reverse=reverse))

    def __eq__(self, other):
        return self.copy() == other if isinstance(other, (self._like, List)) else NotImplemented

    def __lt__(self, other):
        return self.copy() < other[:] if isinstance(other, (self._like, List)) else NotImplemented

    def __le__(self, other):
        return self.copy() <= other[:] if isinstance(other, (self._like, List)) else NotImplemented

    def __gt__(self, other):
        return self.copy() > other[:] if isinstance(other, (self._like, List)) else NotImplemented

    def __ge__(self, other):
        return self.copy() >= other[:] if isinstance(other, (self._like, List)) else NotImplemented

    def __add__(self, other):
        return self.copy() + other[:]

    def __radd__(self, other):
        return other + self.copy()

    def __mul__(self, count):
        return self.copy() * count

    __rmul__ = __mul__

    def __repr__(self):
        return repr(self.copy())

    def __reduce__(self):
        return self._like, (self.copy(),)

    def __copy__(self):
        return self.copy()

    def __deepcopy__(self, known):
        from copy import deepcopy
        return deepcopy(self.copy(), known)


class ByteArray(List, is_inside=True):
    __slots__ = ()
    _like = bytearray

    def __bytes__(self):
        return bytes(self.copy())

    def copy(self):
        return self._copy()


class Dict(Object, MutableMapping, is_inside=True):
    """The same for a dictionary."""

    __slots__ = ()

    def __getitem__(self, key):
        return self._get(key)

    def __contains__(self, key):
        try:
            return self._has(key)
        except TypeError:
            hash(key)
            return False

    def __setitem__(self, key, value):
        self._set(key, value)

    def __delitem__(self, key):
        self._delete(key)

    def __iter__(self):
        return iter(self._copy())

    def copy(self):
        return dict(self)

    def __or__(self, other):
        return self.copy() | dict(other)

    def __ror__(self, other):
        return other | self.copy()

    def __ior__(self, other):
        self.update(other)
        return self

    def __repr__(self):
        return repr(self.copy())

    def __reduce__(self):
        return dict, (self.copy(),)

    __copy__ = copy
    __deepcopy__ = List.__deepcopy__


class Set(Object, MutableSet, is_inside=True):
    """The same for a set."""

    __slots__ = ()
    _from_iterable = set

    def __contains__(self, item):
        try:
            return self._has(item)
        except TypeError:
            hash(item)
            return False

    def __iter__(self):
        return iter(self._copy())

    def copy(self):
        return self._copy()

    def __repr__(self):
        return repr(self._copy())

    def __reduce__(self):
        return set, (list(self),)

    __copy__ = copy
    __deepcopy__ = List.__deepcopy__


# Classes

def member(name, how, number, setter=-1):
    """What a class has under a name: how that works, and the numbers of exports."""
    if how == "none":
        return None
    if how in ("type", "value"):
        return thing(name, (how, number))
    if how == "static":
        return staticmethod(make(number, name, docs.get(number), 0, -1))
    return make(number, name, docs.get(number), {"method": 1, "class": 2, "attribute": 3}[how], setter)


def refuse_change(self, name, *value):
    from dataclasses import FrozenInstanceError
    raise FrozenInstanceError(f"cannot {'assign to' if value else 'delete'} field {name!r}")


def refuse_property(own, number, what):
    name = exports[number][0].rpartition(".")[2]
    raise AttributeError(f"property {name!r} of {type(own).__name__!r} object has no {what}")


class Outside(dict):
    """What a class finds if it needs a name that nothing around it has: the names of its module."""

    def __init__(self, index):
        self.index = index

    def __missing__(self, name):
        what = modules[self.index][-1].get(name)
        if what is not None:
            return thing(name, what)
        try:
            return getattr(builtins, name)
        except AttributeError:
            raise KeyError(name) from None


def names_of(path):
    """What a compiled module has, or `None` for another module."""
    return next((names for name, *_, names in modules if name == path), None)


class Early:
    """One of the compiled modules for a class that is made before anybody can import them."""

    def __init__(self, path):
        self.__path = path

    def __getattr__(self, name):
        what = names_of(self.__path).get(name)
        return Early(f"{self.__path}.{name}") if what is None else thing(name, what)


def space(index):
    """What a module has for the parts of it that Python runs, such as all that it imports."""
    if index not in spaces:
        module, _, _, imports, *_ = modules[index]
        spaces[index] = {"__name__": module, "__builtins__": Outside(index)}
        exec(imports, spaces[index])
    return spaces[index]


def value_class(number):
    """A class whose objects are values: they have a twin in compiled code, and Python has its own."""
    if number not in values:
        kind, name, index, line, text = types[number]
        code = compile("\n" * (line - 1) + text, folder + modules[index][1], "exec", dont_inherit=True)
        exec(code, space(index))
        values[number] = made = space(index)[name]
        register(number, made)
        if kind == "enum":
            for one in made:
                enroll(number, one)
    return values[number]


def thing(name, what):
    """What a module has under a name."""
    how, number = what[:2]
    if how == "function":
        if number not in functions:
            functions[number] = make(number, exports[number][0], docs.get(number), 0, -1)
        return functions[number]
    if how == "type":
        return value_class(number) if types[number][0] in VALUES else values[number]
    if how == "module":
        is_early = not is_ready and names_of(number) is not None
        return Early(number) if is_early else __import__(number, fromlist=[""])
    return make(number, name, None, 0, -1)()


VALUES = ("enum", "flag", "error", "tuple")
functions, spaces, values = {}, {}, {}
is_ready = False
owned = []


def prepare():
    """Makes the classes whose objects stay in compiled code, before it runs its modules."""
    for number, (kind, *what) in enumerate(types):
        if kind == "class":
            module, name, base, maker, *_, fixed = what
            full = f"{module}.{name.rpartition('.')[2]}"
            base = Object if base is None else values[base]
            above = type("type", (type(base),), {}) if fixed else type(base)
            values[number] = made = make_class(full, base, maker, above)
            # Messages show the name that was set last, which now is the one without the module.
            made.__name__, made.__qualname__ = made.__name__, name
            register(number, made)
            owned.append((made, what))
        elif kind in ("List", "ByteArray", "Dict", "Set"):
            of = {name: member(name, "method", export) for name, export in what[0].items()}
            above = globals()[kind]
            values[number] = made = type(kind, (above,), {"__slots__": (), **of}, is_inside=True)
            register(number, made)


def value_of_class(name, value, made):
    """What a class says about an attribute of its objects."""
    if value:
        return value[0]
    problem = f"type object {made.__name__!r} has no attribute {name!r}"
    if value is None:
        problem = f"only the objects of {made.__name__!r} have their {name!r}"
    raise AttributeError(problem, name=name, obj=made)


def ready():
    """Makes the others and completes all of them, once compiled code has run its modules."""
    global is_ready
    for number, (kind, *_) in enumerate(types):
        if kind in VALUES:
            value_class(number)
    for made, (*_, doc, is_frozen, extra, members, fixed) in owned:
        made.__doc__ = doc
        for name, what in members.items():
            setattr(made, name, member(name, *what))
        for name, value in extra.items():
            setattr(made, name, value)
        if is_frozen:
            made.__setattr__ = made.__delattr__ = refuse_change
        for name, value in fixed.items():
            setattr(type(made), name, property(partial(value_of_class, name, value)))
        freeze(made)
    is_ready = True
    atexit.register(finish)


# Modules

class Module(ModuleType):
    def __setattr__(self, name, value):
        if name in type(self)._fixed:
            raise AttributeError(f"{self.__name__}.{name} can't change, because compiled code would not see that")
        super().__setattr__(name, value)

    def __delattr__(self, name):
        self.__setattr__(name, None)
        super().__delattr__(name)

    def __getattr__(self, name):
        # Compiled code has no use for what a module only imports, so nothing has looked for it yet.
        if not name.startswith("__") and name in space(type(self)._index):
            return space(type(self)._index)[name]
        raise AttributeError(f"module {self.__name__!r} has no attribute {name!r}", name=name, obj=self)

    def __dir__(self):
        return {*self.__dict__, *type(self)._fixed, *space(type(self)._index)}


def fill(module, index):
    _, _, doc, _, needs, names = modules[index]
    for needed in needs:
        # They become attributes of the packages they are in.
        __import__(needed)
    of = {"__slots__": (), "_fixed": frozenset(names), "_index": index}
    for name, what in names.items():
        if what[0] == "variable":
            of[name] = property(lambda module, get=make(what[1], name, None, 0, -1): get())
        else:
            setattr(module, name, thing(name, what))
    module.__doc__ = doc
    module.__class__ = type("module", (Module,), of)


def folder_of(module):
    """The folder with the package that a module belongs to, with a slash at its end."""
    path = getattr(getattr(module, "__spec__", None), "origin", None)
    if path is None:
        return ""
    count = module.__name__.count(".") + 1
    if module.__spec__.submodule_search_locations is not None:
        count += 1
    for _ in range(count):
        path = dirname(path)
    return join(path, "")


folder = folder_of(module)
