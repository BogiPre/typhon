# Compiled code in Python programs

Python 3.15 can import what Typhon compiled. Your functions and classes look the same from there, only faster.

## A package for everybody

In a project with a `pyproject.toml`:

```sh
typhon build --wheel
```

This writes two wheels into `dist/`. One has the compiled code for your system next to the source, and the other one only
has the source. `pip` and `uv` take the first one where it fits. Python 3.15 and later use the compiled code in it, and
older versions run the source. Nobody who installs one needs Typhon or a compiler.

To let `uv build` and `pip` do this, name Typhon as the build backend:

```toml
[build-system]
requires = ["typhon-compiler"]
build-backend = "typhon_build"
```

| In `[tool.typhon]` | What it does |
|---|---|
| `packages = ["src/shapes"]` | Names the code, if it isn't in a folder or file called like the project |
| `except = ["shapes.plots"]` | These modules stay as they are, for example because they need NumPy |
| `modules = false` | Compiles only the commands |

**A project with `[project.scripts]`** gets compiled commands: each one is a single program that starts without Python.
Its modules stay source then, unless you say `modules = true`.

`--sdist` packs only the source, and `--editable` makes a wheel that points to your folder. Two builds of the same code
give the same bytes.

## A single module

```sh
typhon build --extension fast.py
```

This puts `fast.abi3t.so` next to `fast.py`, and `import fast` takes it. It works in every Python from 3.15 on, also in the
one without a global lock. Delete it, and Python runs the source again.

## What crosses the border

| Type | What happens |
|---|---|
| `int`, `float`, `bool`, `str`, `bytes`, `None`, tuples, `frozenset` | Copied, except for `bytes` from 4 KB on. Nobody can change them, so nobody can tell |
| A `memoryview` that you pass, also of an `array` or a NumPy array of whole numbers | Shared for the time of the call. What compiled code writes is in your memory at once |
| `list`, `dict`, `set`, `bytearray` that you pass | Copied, and changes are written back when the call is over, also after an exception |
| The same as a result | A new one that belongs to Python |
| The same, if compiled code keeps it, such as a module's `CACHE`, or made it for two places | A view: it can do what a list can, and every change is one of the original. But it is no `list` for `isinstance` and `json` |
| Objects of your classes | Shared, without a copy. Attributes are those of the compiled object |
| Enums, named tuples and exceptions of yours | Ordinary Python classes, made from your source |

Every value is tested on its way in. A wrong type raises `TypeError`, and it has to be exactly right: an `int` is no
`float` here, as in the rest of Typhon. A number of more than 64 bits raises `OverflowError`. Exceptions come out as
Python's own, with a traceback through your source.

**Nothing gets lost silently.** Where Typhon can't keep both sides the same, it says so:

- If compiled code keeps a list that Python still has, the call raises `TypeError` and asks for a copy.
- A variable of a compiled module can't be set from Python.
- Compiled classes can't be the base of Python classes, and their objects can't be pickled or copied.
- Objects of compiled data classes can do all that they could before, but the functions of `dataclasses`, such as
  `asdict`, don't know them.
- Enums, named tuples and exceptions inside of a class or a function can't cross, because Python makes them from the text
  of the module.
- An `__eq__(self, other: object)` has to ask with `isinstance` what the other one is, or it can't cross either.
- Functions as arguments, iterators, `Any`, `async` functions and functions with type parameters can't cross. A public
  name that needs one is an error when you build. Start the name with `_`, or leave out the module.

A call costs about as much as one of a Python function. Lists cost time for each item, so pass one large job instead of
many small ones.

## In the same process

- Compiled code holds Python's lock. Other threads and Ctrl+C wait until the call is over.
- What it prints goes through `sys.stdout`, and `sys.exit` raises `SystemExit`.
- A module that needs `signal` or `faulthandler` is refused, because these belong to the whole process.
- Files are written and functions of `atexit` run when Python ends.
- The first import of a compiled package runs the code of all its compiled modules, not only of those that you import. If
  one of them raises something, every import does, so a module that is only for some systems belongs under `except`.
- It works in one interpreter for each process, the main one.
