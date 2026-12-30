"""It decides by itself that it can't be imported."""

import sys

if sys.maxsize > 5:
    raise ImportError("not here")
