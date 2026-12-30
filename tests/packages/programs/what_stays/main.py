"""What a package does while it is imported happens, whether the program needs its names or not."""

import effects
import parts
from effects.registry import seen
from parts import *
from parts.kinds import Color, Names, closes

print(seen)
print(effects.registry.count, effects.aliases.items, effects.aliases.Config.debug, effects.aliases.total)
print(effects.aliases.where(), effects.guesses.HAS_NUMBER)

print(parts.core.REG, parts.b, parts.second, parts.table)
print(Color("nothing"), Color("red"), sorted(Names(["b"]) | Names(["a"])), Names.made)
print(closes(parts.kinds.Door()), closes(parts.kinds.Wall()))
print(area(2.0), parts.kinds.Square(3.0).area(), parts.shown(4))
