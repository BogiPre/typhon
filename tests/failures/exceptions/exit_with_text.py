"""The text of `sys.exit` comes before what `atexit` runs."""
import atexit
import sys

atexit.register(lambda: print("bye", file=sys.stderr))
if sys.argv:
    sys.exit("text")
print("out")
raise ValueError("x")
