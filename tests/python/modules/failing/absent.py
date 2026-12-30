"""A module that says no while it is imported."""

import sys


class System:
    def __init__(self, name: str) -> None:
        self.name = name


class Absent(ImportError):
    def __init__(self, system: System) -> None:
        super().__init__(f"this is only for {system.name!r}")
        self.system = system


def check(system: System) -> None:
    if system.name != sys.platform:
        raise Absent(system)


check(System(sys.platform))
check(System("others"))
