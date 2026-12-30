"""Compiled code."""

from my_kit.inner import OFFSET


def double(n: int) -> int:
    return n * 2 + OFFSET


def fail() -> None:
    raise ValueError("on purpose")
