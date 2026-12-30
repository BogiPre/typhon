"""Coroutines next to classes as values, whose number nobody may take for an object of theirs."""

import asyncio
from typing import Any


class Closed:
    def __del__(self) -> None:
        print("closed")


async def four() -> int:
    print("four")
    return 4


async def show() -> None:
    print("shown", await four())


value: Any = int
kinds: list[type] = [int, str, Closed]
closed: Any = Closed()
print(asyncio.run(four()), value, kinds[0], list[int])
asyncio.run(show())
loop = asyncio.new_event_loop()
print(loop.run_until_complete(four()))
loop.close()
closed = Closed
print(closed is kinds[2], asyncio.run(four()))
