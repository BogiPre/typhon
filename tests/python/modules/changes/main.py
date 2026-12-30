"""Random changes of values that are in several places. Whatever is the same object stays one."""

import random
from collections.abc import MutableMapping, MutableSequence
from zlib import crc32

import anything


def shape(value, known):
    """What is in a value, with a number instead of an object that was there already."""
    if isinstance(value, (MutableSequence, MutableMapping)):
        if id(value) in known:
            return known[id(value)]
        known[id(value)] = f"same as {len(known)}"
    if isinstance(value, MutableMapping):
        return {key: shape(item, known) for key, item in value.items()}
    if isinstance(value, (tuple, MutableSequence)):
        return [shape(item, known) for item in value]
    return sorted(value) if isinstance(value, set) else value


def example(seed):
    draw = random.Random(seed)
    several = [[draw.randrange(9) for _ in range(draw.randrange(4))] for _ in range(3)]

    def numbers():
        return draw.choice(several) if draw.random() < 0.6 else [draw.randrange(9)]

    args = (
        [numbers() for _ in range(draw.randrange(4))],
        numbers(),
        {str(draw.randrange(6)): numbers() for _ in range(draw.randrange(3))},
        {draw.randrange(9) for _ in range(3)},
        [draw.choice([numbers(), "a", 5]) for _ in range(draw.randrange(3))],
        (numbers(), 1),
    )
    steps = [(draw.randrange(23), draw.randrange(9), draw.randrange(9)) for _ in range(draw.randrange(12))]
    try:
        result = anything.run(*args, steps)
    except ValueError as error:
        result = str(error)
    return shape((args, result), {})


print(example(1))
for start in range(0, 5000, 100):
    print(start, crc32(repr([example(seed) for seed in range(start, start + 100)]).encode()))
