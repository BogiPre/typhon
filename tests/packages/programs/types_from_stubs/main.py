"""Types come from a `.pyi` next to a module, or from a package that only has those."""

import asyncio

from other import parse
from plain import LIMIT, Stack, ask, later, make, pick, several
from plain.facts import LAST, Config, joined, show, soon

print(make(2), make(2, 5), pick([]), pick(["a"]), pick([], "b"))
print(parse("a,b"), parse("", True))
stack = Stack()
print(stack.top(), stack.push(3).push(4).top(), len(Stack().items))
print(LIMIT, ask(3), several("a"), asyncio.run(later(4)))
# These stubs say less than the code, or are about another class with the same name.
print(LAST, joined(["a", "b"]), joined(iter(["c"]), "!"), show(Config("one")), asyncio.run(soon(1)))
