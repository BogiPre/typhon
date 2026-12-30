import sys

if sys.version_info >= (3, 20):
    from typing import NamedTuple, Protocol, Self, override
else:
    from typing_extensions import NamedTuple, Protocol, Self, override

try:
    from typing import Literal
except ImportError:
    from typing_extensions import Literal

__all__ = ["Literal", "NamedTuple", "Protocol", "Self", "override"]
