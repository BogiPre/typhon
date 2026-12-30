"""What `object` does for a special method, asked by one that replaces it, while classes are values."""

from typing import Any


class Watched:
    def __init__(self) -> None:
        self.x = 1

    def __getattribute__(self, name: str) -> Any:
        if name == "y":
            return 5
        return super().__getattribute__(name)

    def __setattr__(self, name: str, value: Any) -> None:
        print("set", name)
        super().__setattr__(name, value)

    def __dir__(self) -> list[str]:
        return ["x"] + [name for name in super().__dir__() if name == "__init__"]


def is_watched(value: Any) -> bool:
    return isinstance(value, Watched)


watched = Watched()
watched.x = 3
print(watched.x, watched.y, getattr(watched, "x"), is_watched(3), is_watched(watched))
print(dir(watched), list[int])
