# The variables that this program was started with, which `os.environ` has.
from builtins.abstract import _MutableMapping
from typing import Iterator
def OsVariables() -> str: ...
def SysPlatform() -> str: ...

_ignores_case = SysPlatform() == "win32"

def _own_name(name: str) -> str:
    return name.upper() if _ignores_case else name

class _Environ(_MutableMapping[str, str]):
    __module__ = "os"

    def __init__(self) -> None:
        self._data: dict[str, str] = {}
        for entry in OsVariables().split("\0"):
            name, sign, value = entry.partition("=")
            if sign:
                self._data.setdefault(_own_name(name), value)

    def __getitem__(self, key: str) -> str:
        name = _own_name(key)
        if name not in self._data:
            raise KeyError(key)
        return self._data[name]

    def __setitem__(self, key: str, value: str) -> None:
        if "\0" in key or "\0" in value:
            raise ValueError("embedded null character" if _ignores_case else "embedded null byte")
        if "=" in key:
            raise ValueError("illegal environment variable name")
        self._data[_own_name(key)] = value

    def __delitem__(self, key: str) -> None:
        name = _own_name(key)
        if name not in self._data:
            raise KeyError(key)
        del self._data[name]

    def __iter__(self) -> Iterator[str]:
        return iter(list(self._data))

    def __len__(self) -> int:
        return len(self._data)

    def __contains__(self, key: str) -> bool:
        return _own_name(key) in self._data

    def __repr__(self) -> str:
        return f"environ({self._data!r})"

    def copy(self) -> dict[str, str]:
        return self._data.copy()

    def __or__(self, other: dict[str, str]) -> dict[str, str]:
        return self._data | other

    def __ror__(self, other: dict[str, str]) -> dict[str, str]:
        return other | self._data

    def __ior__(self, other: dict[str, str]) -> _Environ:
        self.update(other)
        return self

environ = _Environ()
