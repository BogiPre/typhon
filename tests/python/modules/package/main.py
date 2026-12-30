"""A package with several modules that import each other."""

import importlib
import sys

import kit
import kit.numbers
from kit import LIMIT, area, deep, twice
from kit.inner import Tree, grow

print(kit.__version__, kit.__doc__, kit.__name__, sorted(kit.__all__), kit.__path__ == [kit.__path__[0]])
print(twice(4), twice is kit.numbers.double, twice.__name__, LIMIT, kit.numbers.RATE, kit.numbers.NAMES, area(1.0))
print(kit.numbers.count, kit.numbers.limit(), deep.Tree is Tree, grow(Tree(3)).size, kit.numbers.count)
print(sys.modules["kit.inner.deep"] is deep, deep.numbers is kit.numbers, kit.math is __import__("math"))
print(importlib.import_module("kit.inner.deep") is deep, deep.__package__, deep.__spec__.name, kit.inner.__name__)
print(sorted(name for name in dir(kit.numbers) if not name.startswith("_")))
print([name for name in dir(kit) if not name.startswith("_")])
print(kit.numbers.digits, kit.numbers.floor(2.5))
print(deep.size_of(Tree(3)), deep.size_of(Tree(300)) is deep.Size.LARGE, list(deep.Size), deep.same is deep.numbers)
kit.numbers.extra = 5
print(kit.numbers.extra, hasattr(kit, "nothing"))
try:
    kit.numbers.nothing
except AttributeError as error:
    print(error, error.name)
exec("from kit import *")
print("area" in vars(), "LIMIT" in vars())
