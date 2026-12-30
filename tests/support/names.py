"""Prints an import of every public name in some modules of Python, for a test that looks for those that Typhon
doesn't know."""

import contextlib
import importlib
import importlib.util
import io
import keyword
import pkgutil
import sys
import warnings

warnings.simplefilter("ignore")
for name in sorted(sys.stdlib_module_names):
    if importlib.util.find_spec(name):
        print(f"import {name}")
for name in sys.argv[1:]:
    # `import this` prints something.
    with contextlib.redirect_stdout(io.StringIO()):
        module = importlib.import_module(name)
    names = {*dir(module), *(part.name for part in pkgutil.iter_modules(getattr(module, "__path__", [])))}
    for part in sorted(names):
        if not part.startswith("_") and not keyword.iskeyword(part):
            print(f"from {name} import {part}")
