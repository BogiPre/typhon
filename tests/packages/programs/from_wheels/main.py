"""Packages from wheels, one of them without types, are compiled with the program."""

import onefile
import shapes
from shapes import Box, circle
from shapes.extra.round import circle as again

print(shapes.__version__, shapes.unit, Box(2.0, 3.0).area())
print(shapes.total([Box(2.0), shapes.unit]), circle(1.0) == again(1.0))
print(onefile.join(["a", "b"]), onefile.count(["x", "y", "x"]))
