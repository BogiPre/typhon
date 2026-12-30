"""The annotations of a function name a class that comes later, and somebody asks for them before."""


def find(name: str, all: "list[str]", first: list[Unfinished] | None = None) -> None: ...


print(find.__name__)
print(find.__annotations__)


class Unfinished: ...
