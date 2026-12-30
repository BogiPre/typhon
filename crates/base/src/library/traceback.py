# Later: extract_stack format_stack print_last print_stack walk_stack
# What Python says about exceptions, and the same taken apart.
import linecache
import sys
from builtins.based import _list
from io import TextIOBase
from types import FrameType, TracebackType
from typing import Any, Callable, Iterable, Iterator

def ErrorLine(error: BaseException) -> str: ...
def ErrorNotes(error: BaseException) -> str: ...
def ErrorTrace(error: BaseException) -> str: ...
def RefuseLater(allowed: bool, text: str) -> None: ...

_CAUSE = "\nThe above exception was the direct cause of the following exception:\n\n"
_CONTEXT = "\nDuring handling of the above exception, another exception occurred:\n\n"
# How often the same call is shown in a row.
_REPEATS = 3

# One call.
class FrameSummary:
    def __init__(
        self, filename: str, lineno: int | None, name: str, *, lookup_line: bool = True,
        locals: dict[str, Any] | None = None, line: str | None = None, end_lineno: int | None = None,
        colno: int | None = None, end_colno: int | None = None
    ) -> None:
        self.filename = filename
        self.lineno = lineno
        self.end_lineno = lineno if end_lineno is None else end_lineno
        self.colno = colno
        self.end_colno = end_colno
        self.name = name
        self.locals: dict[str, str] | None = {key: repr(value) for key, value in locals.items()} if locals else None
        self._line = line
        # What Typhon wrote about a real call, with marks below the part that failed.
        self._shown = ""
        if lookup_line:
            self.line

    @property
    def line(self) -> str | None:
        if self._line is None and self.lineno is not None:
            self._line = linecache.getline(self.filename, self.lineno)
        return None if self._line is None else self._line.partition("\n")[0].strip()

    def _parts(self) -> tuple[str, int | None, str, str | None]:
        return self.filename, self.lineno, self.name, self.line

    def __eq__(self, other: FrameSummary) -> bool:
        return (
            self.filename == other.filename and self.lineno == other.lineno and self.name == other.name
            and self.locals == other.locals
        )

    def __eq__(self, other: tuple[str, int | None, str, str | None]) -> bool:
        return self._parts() == other

    def __getitem__(self, pos: int) -> str | int | None:
        return self._parts()[pos]

    def __iter__(self) -> Iterator[str | int | None]:
        yield from self._parts()

    def __repr__(self) -> str:
        return f"<FrameSummary file {self.filename}, line {self.lineno} in {self.name}>"

    def __len__(self) -> int:
        return 4

class StackSummary(_list[FrameSummary]):
    @classmethod
    def extract(
        cls, frame_gen: Iterable[tuple[FrameType, int]], *, limit: int | None = None, lookup_lines: bool = True,
        capture_locals: bool = False
    ) -> StackSummary:
        RefuseLater(not capture_locals, "`capture_locals` is not supported yet")
        calls = [
            FrameSummary(frame.f_code.co_filename, number, frame.f_code.co_name, lookup_line=lookup_lines)
            for frame, number in frame_gen
        ]
        return StackSummary(_limited(calls, limit))

    @classmethod
    def from_list(cls, a_list: Iterable[FrameSummary]) -> StackSummary:
        return StackSummary(a_list)

    @classmethod
    def from_list(cls, a_list: Iterable[tuple[str, int | None, str, str | None]]) -> StackSummary:
        return StackSummary([FrameSummary(file, number, name, line=line) for file, number, name, line in a_list])

    def format_frame_summary(self, frame_summary: FrameSummary) -> str:
        shown = frame_summary._shown
        if not shown:
            has_marks = frame_summary.colno is not None and frame_summary.end_colno is not None
            RefuseLater(not has_marks, "marks below the line of a `FrameSummary` of your own are not supported yet")
            line = frame_summary.line
            shown = f'  File "{frame_summary.filename}", line {frame_summary.lineno}, in {frame_summary.name}\n'
            shown += f"    {line}\n" if line else ""
        for name, value in sorted((frame_summary.locals or {}).items()):
            shown += f"    {name} = {value}\n"
        return shown

    def format(self) -> list[str]:
        return _counted([((one.filename, one.lineno, one.name), self.format_frame_summary(one)) for one in self])

# Many equal calls in a row are only counted. The first part of each says which ones are equal.
def _counted[T](calls: list[tuple[T, str]]) -> list[str]:
    result: list[str] = []
    count = 0
    for at, (place, shown) in enumerate(calls):
        if at > 0 and calls[at - 1][0] != place:
            result.extend(_repeated(count))
            count = 0
        count += 1
        if count <= _REPEATS:
            result.append(shown)
    return result + _repeated(count)

def _repeated(count: int) -> list[str]:
    more = count - _REPEATS
    return [f"  [Previous line repeated {more} more time{'s' if more > 1 else ''}]\n"] if more > 0 else []

def _limited[T](calls: list[T], limit: int | None) -> list[T]:
    return calls if limit is None else calls[:limit] if limit >= 0 else calls[limit:]

# The text of each call, whose first line has its place.
def _calls(tb: TracebackType | None, limit: int | None) -> list[str]:
    calls: list[tuple[str, str]] = []
    while tb is not None:
        shown = tb._shown_call
        calls.append((shown.partition("\n")[0], shown))
        tb = tb.tb_next
    return _counted(_limited(calls, limit))

# What Python writes about an exception, those that led to it, and those in a group.
class _Shown:
    # Its calls, and the lines about the exception itself.
    def _lines(self) -> tuple[list[str], list[str]]:
        raise NotImplementedError

    # What led to it, and the text between the two.
    def _before(self) -> tuple[_Shown | None, str]:
        raise NotImplementedError

    def _parts(self) -> list[_Shown] | None:
        raise NotImplementedError

    def _only(self, show_group: bool) -> list[str]:
        _, last = self._lines()
        return last + self._last_inside("   ") if show_group else last

    # What is in a group, each level further to the right.
    def _last_inside(self, margin: str) -> list[str]:
        result: list[str] = []
        for inner in self._parts() or []:
            result.extend([margin + line + "\n" for line in "".join(inner._only(False))[:-1].split("\n")])
            result.extend(inner._last_inside(margin + "   "))
        return result

    def _pieces(self, chain: bool, page: _Page) -> list[str]:
        # Each exception with what follows it, the last one first.
        followed: list[tuple[_Shown, str]] = [(self, "")]
        while chain:
            before, link = followed[-1][0]._before()
            if before is None:
                break
            followed.append((before, link))
        result: list[str] = []
        for whole, link in reversed(followed):
            result.extend(whole._own_pieces(chain, page))
            if link:
                result.append(page.add(link))
        return result

    def _own_pieces(self, chain: bool, page: _Page) -> list[str]:
        parts = self._parts()
        if parts is not None and page.depth > page.max_depth:
            return [page.add(f"... (max_group_depth is {page.max_depth})\n")]
        is_first = parts is not None and page.depth == 0
        page.depth += is_first
        result: list[str] = []
        calls, last = self._lines()
        if calls:
            title = "Traceback" if parts is None else "Exception Group Traceback"
            result.append(page.add(f"{title} (most recent call last):\n", "+" if is_first else "|"))
            result.extend([page.add(call) for call in calls])
        result.extend([page.add(line) for line in last])
        if parts is not None:
            result.extend(page.inner(parts, chain))
        page.depth -= is_first
        return result

class _Page:
    def __init__(self, max_width: int = 15, max_depth: int = 10) -> None:
        self.max_width = max_width
        self.max_depth = max_depth
        # How many groups are around a line, and whether the last one still needs a line below it.
        self.depth = 0
        self.needs_end = False

    # Adds the margin of the groups to each line.
    def add(self, text: str, mark: str = "|") -> str:
        if self.depth == 0:
            return text
        margin = "  " * self.depth + mark + " "
        return "".join([margin + line for line in text.splitlines(True)])

    # What is in a group, with a line above each part.
    def inner(self, parts: list[_Shown], chain: bool) -> list[str]:
        result: list[str] = []
        count = min(len(parts), self.max_width + 1)
        margin = "  " * self.depth
        for index in range(count):
            # If this ends with a group, the line below that is enough.
            self.needs_end = index == count - 1
            title = str(index + 1) if index < self.max_width else "..."
            result.append(f"{margin}{'  ' if index else '+-'}+---------------- {title} ----------------\n")
            self.depth += 1
            if index < self.max_width:
                result.extend(parts[index]._pieces(chain, self))
            else:
                more = len(parts) - index
                result.append(self.add(f"and {more} more exception{'s' if more > 1 else ''}\n"))
            if self.needs_end:
                result.append(f"{margin}  +------------------------------------\n")
                self.needs_end = False
            self.depth -= 1
        return result

# An exception that is only written once.
class _Told(_Shown):
    def __init__(self, error: BaseException | None, tb: TracebackType | None, limit: int | None) -> None:
        self.lines = (_calls(tb, limit), _last(error))
        self.before: tuple[_Shown | None, str] = (None, "")
        self.parts: list[_Shown] | None = None

    def _lines(self) -> tuple[list[str], list[str]]:
        return self.lines

    def _before(self) -> tuple[_Shown | None, str]:
        return self.before

    def _parts(self) -> list[_Shown] | None:
        return self.parts

    def _join(self, cause: _Told | None, context: _Told | None, parts: list[_Told] | None) -> None:
        self.before = (context, _CONTEXT) if cause is None else (cause, _CAUSE)
        self.parts = None if parts is None else [part for part in parts]

def _tell(error: BaseException | None, tb: TracebackType | None, limit: int | None) -> _Told:
    told = _Told(error, tb, limit)
    if error is not None:
        _follow(told, error, True, lambda error: _Told(error, error.__traceback__, limit), _Told._join)
    return told

# Goes over everything that led to an exception or is in it, each of them once. Exceptions can lead
# to each other in circles, and more often than calls can be in each other.
def _follow[T](
    first: T, error: BaseException, compact: bool, of: Callable[[BaseException], T],
    join: Callable[[T, T | None, T | None, list[T] | None], None]
) -> None:
    seen = {id(error)}

    def new(error: BaseException | None) -> T | None:
        if error is None or id(error) in seen:
            return None
        seen.add(id(error))
        return of(error)

    waiting = [(first, error)]
    while waiting:
        whole, error = waiting.pop()
        cause = new(error.__cause__)
        if cause is not None and error.__cause__ is not None:
            waiting.append((cause, error.__cause__))
        context: T | None = None
        if not compact or cause is None and not error.__suppress_context__:
            context = new(error.__context__)
            if context is not None and error.__context__ is not None:
                waiting.append((context, error.__context__))
        parts: list[T] | None = None
        if isinstance(error, BaseExceptionGroup):
            parts = []
            for inner in error.exceptions:
                seen.add(id(inner))
                part = of(inner)
                parts.append(part)
                waiting.append((part, inner))
        join(whole, cause, context, parts)

# An exception as it was when this was made, without the exception itself.
class TracebackException(_Shown):
    def __init__(
        self, exc_type: type[BaseException] | None, exc_value: BaseException | None, exc_traceback: TracebackType | None,
        *, limit: int | None = None, lookup_lines: bool = True, capture_locals: bool = False, compact: bool = False,
        max_group_width: int = 15, max_group_depth: int = 10, _seen: set[int] | None = None
    ) -> None:
        RefuseLater(not capture_locals, "`capture_locals` is not supported yet")
        self.max_group_width = max_group_width
        self.max_group_depth = max_group_depth
        self.stack = extract_tb(exc_traceback, limit)
        self._last = _last(exc_value)
        self.exc_type_str, _, self._text = self._last[0][:-1].partition(": ")
        self.__notes__: list[str] | None = None if exc_value is None else exc_value._notes
        self.__suppress_context__ = exc_value is not None and exc_value.__suppress_context__
        self.__cause__: TracebackException | None = None
        self.__context__: TracebackException | None = None
        self.exceptions: list[TracebackException] | None = None
        if exc_value is None or _seen is not None:
            return

        def of(error: BaseException) -> TracebackException:
            return TracebackException(
                type(error), error, error.__traceback__, limit=limit, lookup_lines=lookup_lines,
                max_group_width=max_group_width, max_group_depth=max_group_depth, _seen=set()
            )

        _follow(self, exc_value, compact, of, TracebackException._join)

    def _join(
        self, cause: TracebackException | None, context: TracebackException | None,
        parts: list[TracebackException] | None
    ) -> None:
        self.__cause__ = cause
        self.__context__ = context
        self.exceptions = parts

    @classmethod
    def from_exception(
        cls, exc: BaseException, *, limit: int | None = None, lookup_lines: bool = True, capture_locals: bool = False,
        compact: bool = False, max_group_width: int = 15, max_group_depth: int = 10
    ) -> TracebackException:
        return TracebackException(
            type(exc), exc, exc.__traceback__, limit=limit, lookup_lines=lookup_lines, capture_locals=capture_locals,
            compact=compact, max_group_width=max_group_width, max_group_depth=max_group_depth
        )

    def __str__(self) -> str:
        return self._text

    def __eq__(self, other: TracebackException) -> bool:
        return (
            self.stack == other.stack and self._last == other._last and self.exceptions == other.exceptions
            and self.__cause__ == other.__cause__ and self.__context__ == other.__context__
            and self.__suppress_context__ == other.__suppress_context__
            and self.max_group_width == other.max_group_width and self.max_group_depth == other.max_group_depth
        )

    def format_exception_only(self, *, show_group: bool = False) -> Iterator[str]:
        yield from self._only(show_group)

    def format(self, *, chain: bool = True) -> Iterator[str]:
        yield from self._pieces(chain, _Page(self.max_group_width, self.max_group_depth))

    def _lines(self) -> tuple[list[str], list[str]]:
        return self.stack.format(), self._last

    def _before(self) -> tuple[_Shown | None, str]:
        if self.__cause__ is not None:
            return self.__cause__, _CAUSE
        return None if self.__suppress_context__ else self.__context__, _CONTEXT

    def _parts(self) -> list[_Shown] | None:
        return None if self.exceptions is None else [part for part in self.exceptions]

    def print(self, *, file: TextIOBase | None = None, chain: bool = True) -> None:
        (file or sys.stderr).write("".join(self.format(chain=chain)))

# The line with the text of an exception, and its notes.
def _last(error: BaseException | None) -> list[str]:
    if error is None:
        return ["NoneType: None\n"]
    return [ErrorLine(error)] + [line + "\n" for line in ErrorNotes(error).split("\n")[:-1]]

def walk_tb(tb: TracebackType | None) -> Iterator[tuple[FrameType, int]]:
    while tb is not None:
        yield tb.tb_frame, tb.tb_lineno
        tb = tb.tb_next

def extract_tb(tb: TracebackType | None, limit: int | None = None) -> StackSummary:
    calls: list[FrameSummary] = []
    while tb is not None:
        shown = tb._shown_call
        code = tb.tb_frame.f_code
        line = shown.partition("\n")[2].partition("\n")[0]
        call = FrameSummary(code.co_filename, tb.tb_lineno, code.co_name, line=line, lookup_line=False)
        call._shown = shown
        calls.append(call)
        tb = tb.tb_next
    return StackSummary(_limited(calls, limit))

# The variables of a call that failed are freed already.
def clear_frames(tb: TracebackType | None) -> None:
    pass

def format_list(extracted_list: Iterable[FrameSummary]) -> list[str]:
    return StackSummary.from_list(extracted_list).format()

def format_list(extracted_list: Iterable[tuple[str, int | None, str, str | None]]) -> list[str]:
    return StackSummary.from_list(extracted_list).format()

def print_list(extracted_list: Iterable[FrameSummary], file: TextIOBase | None = None) -> None:
    (file or sys.stderr).write("".join(format_list(extracted_list)))

def print_list(
    extracted_list: Iterable[tuple[str, int | None, str, str | None]], file: TextIOBase | None = None
) -> None:
    (file or sys.stderr).write("".join(format_list(extracted_list)))

def format_tb(tb: TracebackType | None, limit: int | None = None) -> list[str]:
    return _calls(tb, limit)

def print_tb(tb: TracebackType | None, limit: int | None = None, file: TextIOBase | None = None) -> None:
    (file or sys.stderr).write("".join(format_tb(tb, limit)))

def format_exception_only(exc: BaseException | None, /, *, show_group: bool = False) -> list[str]:
    return _format_only(exc, show_group=show_group)

# The compiler takes this if somebody writes the class of an exception in front of it.
def _format_only(value: BaseException | None, *, show_group: bool = False) -> list[str]:
    return _tell(value, None, None)._only(True) if show_group else _last(value)

def format_exception(exc: BaseException | None, /, *, limit: int | None = None, chain: bool = True) -> list[str]:
    return _format_of_three(exc, None if exc is None else exc.__traceback__, limit, chain)

def _format_of_three(
    value: BaseException | None, tb: TracebackType | None, limit: int | None = None, chain: bool = True
) -> list[str]:
    return _tell(value, tb, limit)._pieces(chain, _Page())

# The same as one text. If it is all of it, that is what Typhon writes about an exception that nobody handles.
def _whole(exc: BaseException | None, limit: int | None = None, chain: bool = True) -> str:
    if exc is None:
        return "NoneType: None\n"
    return ErrorTrace(exc) if limit is None and chain else "".join(format_exception(exc, limit=limit, chain=chain))

def print_exception(
    exc: BaseException | None, /, *, limit: int | None = None, file: TextIOBase | None = None, chain: bool = True
) -> None:
    (file or sys.stderr).write(_whole(exc, limit, chain))

def _print_of_three(
    value: BaseException | None, tb: TracebackType | None, limit: int | None = None, file: TextIOBase | None = None,
    chain: bool = True
) -> None:
    (file or sys.stderr).write("".join(_format_of_three(value, tb, limit, chain)))

def format_exc(limit: int | None = None, chain: bool = True) -> str:
    return _whole(sys.exception(), limit, chain)

def print_exc(limit: int | None = None, file: TextIOBase | None = None, chain: bool = True) -> None:
    print_exception(sys.exception(), limit=limit, file=file, chain=chain)
