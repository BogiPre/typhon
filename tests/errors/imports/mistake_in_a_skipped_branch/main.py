"""Python reads a branch that never runs, too."""

import sys

if sys.version_info < (3, 0):
    print "old"
