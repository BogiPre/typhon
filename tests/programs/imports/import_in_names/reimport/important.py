from .import _import
from ._import import (
    imported,
)


def what_is_important() -> str:
    return _import.imported.upper()
