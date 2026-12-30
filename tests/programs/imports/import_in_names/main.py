"""The names of modules can have the word `import` in them."""

from importlib import metadata
from importlib.metadata import PackageNotFoundError, version

from importer import load
from reimport import important
from reimport.important import what_is_important

for ask in (version, metadata.version):
    try:
        print(ask("there-is-no-such-package"))
    except PackageNotFoundError as error:
        print("missing:", error)
print(load("a"), what_is_important(), important.imported)
