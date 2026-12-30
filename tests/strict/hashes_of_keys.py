"""A dictionary asks its keys for a hash, and never its values."""


class Open:
    def __eq__(self, other: object) -> bool:
        raise TypeError("an open one is equal to nothing")

    def __hash__(self) -> int:
        raise TypeError("an open one has no hash")


kept: dict[tuple[str, int], Open] = {}
kept["a", 1] = Open()
kept["b", 2] = Open()
print(("a", 1) in kept, ("b", 1) in kept, len(kept))
