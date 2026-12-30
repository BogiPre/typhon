"""A function for `sys.excepthook` gets its types from there, and `TracebackType` its import."""

import sys


def hook(kind, value, trace):
    print("hook:", kind.__name__, value, trace is None)
    sys.exit(0)


sys.excepthook = hook
raise ValueError("x")
