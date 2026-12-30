"""Names from `builtins` mean the same as without the import, also under another name."""

import builtins
from builtins import classmethod, delattr, getattr, hasattr, issubclass, len, property, setattr, staticmethod
from builtins import print as show


class A:
    x: int = 1

    @property
    def y(self) -> int:
        return 2

    @classmethod
    def z(cls) -> int:
        return 3

    @staticmethod
    def w() -> int:
        return 4


a = A()
show(len("ab"), a.y, A.z(), A.w(), getattr(a, "x"), hasattr(a, "x"), issubclass(A, object))
setattr(a, "x", 5)
builtins.print(a.x)
delattr(a, "x")
builtins.print(a.x)
