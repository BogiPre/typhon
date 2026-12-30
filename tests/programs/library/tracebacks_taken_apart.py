"""The classes of `traceback`: calls, whole stacks, and exceptions without the exception."""

import sys
import traceback
from traceback import FrameSummary, StackSummary, TracebackException


def deep(n: int) -> int:
    if n == 0:
        return int(name("a/x"))
    return deep(n - 1)


def name(path: str) -> str:
    return path.rpartition("/")[2]


try:
    deep(5)
except ValueError as error:
    stack = traceback.extract_tb(error.__traceback__)
    print(len(stack), [(name(call.filename), call.lineno, call.name, call.line) for call in stack])
    first = stack[0]
    print(first[1], first[2], first[3], len(first), first == first, first == stack[1], first.locals)
    print(repr(first).rpartition("/")[2], [part for part in first][1:])
    print(first == (first.filename, first.lineno, "<module>", "deep(5)"), first.end_lineno == first.lineno)
    for line in stack.format():
        print(line, end="")
    print(traceback.format_list(stack) == stack.format() == traceback.format_tb(error.__traceback__))
    print([call.lineno for call in traceback.extract_tb(error.__traceback__, 2)])
    print([call.lineno for call in traceback.extract_tb(error.__traceback__, limit=-2)])
    walked = StackSummary.extract(traceback.walk_tb(error.__traceback__), limit=3)
    for line in walked.format():
        print(line, end="")
    print([(frame.f_code.co_name, number) for frame, number in traceback.walk_tb(error.__traceback__)])
    whole = TracebackException.from_exception(error)
    print(str(whole), whole.exc_type_str, len(whole.stack), whole.__cause__ is None, whole.__context__ is None, whole.exceptions is None)
    print(list(whole.format_exception_only()), whole.__notes__, whole.__suppress_context__)
    whole.print(file=sys.stdout)
    print("".join(whole.format()) == traceback.format_exc())
    print(whole == TracebackException.from_exception(error), whole == TracebackException.from_exception(KeyError(1)))
    traceback.clear_frames(error.__traceback__)

own = [("a.py", 3, "f", "x = 1"), ("b.py", 4, "g", None), ("b.py", 4, "g", None)]
print(traceback.format_list(own))
traceback.print_list(own, file=sys.stdout)
made = StackSummary.from_list(own * 1)
made.append(FrameSummary("c.py", 7, "h", line="  y = 2  ", locals={"b": [1], "a": "text"}))
made.extend([FrameSummary("c.py", 8, "h", line="again()")] * 6)
print(len(made), made[-1].line, made[3].locals)
print("".join(made.format()))

try:
    try:
        raise KeyError("one")
    except KeyError:
        raise ValueError("two") from OSError("three")
except ValueError as error:
    error.add_note("a note")
    for compact in (True, False):
        whole = TracebackException(type(error), error, error.__traceback__, compact=compact)
        print(str(whole), whole.__notes__, whole.__suppress_context__)
        print(whole.__cause__ is None, whole.__context__ is None)
        print("".join(whole.format()))
        print(len(list(whole.format(chain=False))))

many = ExceptionGroup("many", [ExceptionGroup(f"g{n}", [ValueError(n), KeyError(n)]) for n in range(4)])
for width, depth in ((15, 10), (2, 10), (3, 1), (1, 0)):
    whole = TracebackException.from_exception(many, max_group_width=width, max_group_depth=depth)
    print("".join(whole.format()))
print(list(whole.format_exception_only(show_group=True)))
