"""Functions that get a frame, a traceback, or a dictionary that nobody can change."""

from types import MappingProxyType as Shown


def total(numbers):
    return sum(numbers.values())


def deepest(trace):
    while trace.tb_next is not None:
        trace = trace.tb_next
    return trace.tb_frame


print(total(Shown({"a": 1})))
try:
    raise ValueError("x")
except ValueError as error:
    print(deepest(error.__traceback__).f_code.co_name)
