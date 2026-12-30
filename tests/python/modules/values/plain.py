"""Functions with every kind of value that isn't an object of a class."""


def add(a: int, b: int = 2) -> int:
    """The sum."""
    return a + b


def half(x: float, by: float = -2.0) -> float:
    return x / by


def is_even(n: int) -> bool:
    return n % 2 == 0


def either(a: bool, b: bool = True) -> bool:
    return a or b


def shout(text: str, /, times: int = 1, *, end: str = "!") -> str:
    return text.upper() * times + end


def flip(data: bytes) -> bytes:
    return data[::-1]


def nothing(n: int | None = None) -> None:
    pass


def unit(value: tuple[()]) -> tuple[()]:
    return value


def shown(x: float = 1.0, between: str = "\t", is_loud: bool = False) -> str:
    """Has a\ttab.

    And
        more lines.
    """
    return f"{x}{between}{is_loud}"


def one_of(value: bytearray | set[int] | list[int] | None) -> bytearray | set[int] | list[int] | None:
    return value


def maybe(text: str | None) -> str | None:
    return None if text is None else text.strip() or None


def kind(value: int | float | str | bool | bytes | None | list[int]) -> str:
    match value:
        case None:
            return "nothing"
        case bool():
            return "bool"
        case int():
            return "int"
        case float():
            return "float"
        case str():
            return "str"
        case bytes():
            return "bytes"
        case _:
            return f"list of {len(value)}"


def swap(pair: tuple[int, str]) -> tuple[str, int]:
    return pair[1], pair[0]


def row(items: tuple[float, ...]) -> tuple[float, ...]:
    return tuple(item * 2 for item in items)


def empty() -> tuple[()]:
    return ()


def large(n: int) -> int:
    return n * n * n


def total(*numbers: int, start: int = 0) -> int:
    return sum(numbers, start)


def named(first: str, **more: int) -> dict[str, int]:
    return {first: len(more)} | more


def made(size: int, name: str = str(1 + 1), scale: float = 0.5 * 3) -> str:
    return f"{name}:{size * scale}"


def lines(count: int) -> list[str]:
    return [f"line {n}" for n in range(count)]


def frozen(items: frozenset[int]) -> frozenset[int]:
    return items | {0}
