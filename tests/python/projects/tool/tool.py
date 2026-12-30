"""A project with a single file, whose command is a compiled program."""

import sys


def main() -> int:
    print("arguments:", *sys.argv[1:])
    return len(sys.argv) - 1
